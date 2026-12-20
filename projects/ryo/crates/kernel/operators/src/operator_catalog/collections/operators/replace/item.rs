//! Catalog and execution behavior for the replace operator.
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort as _;
use crate::compare::types::{LiteralText, MadeText};
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::recipe_binding::schema::ByteMatcher;
use crate::kernels::concepts::replace_kernel::interface::ReplaceKernelServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::observation::interface::ObservationServicePort as _;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, ExtendedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::ReplaceArguments;
use instrumentation::Instruments as _;
use regex::bytes::Regex;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextCount, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;

/// The input steps read by this call, in written order.
fn inputs(arguments: &ReplaceArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &ReplaceArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Shape::from(ExtendedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        [ShapeColumn {
            name: arguments.output.clone(),
            kind: CellKind::Symbol,
        }],
    )))
}

/// Whether the matcher emitted a replacement for this source spelling.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rewrite {
    /// The input spelling contains no match.
    Original,
    /// The replacement bytes are in the reusable output buffer.
    Replaced,
}

impl<'scan, Session> ReplaceKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
    Session::Writer: TableWriteServicePort,
{
    type Arguments = ReplaceArguments;
    /// Append rewritten text IDs through the current worker dictionary.
    fn replace(
        &mut self,
        arguments: &ReplaceArguments,
        pattern: &Result<Regex, OperatorFault>,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let (input, resources, writer) = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let column =
                    ColumnNumber::from(DeclaredFieldIndex::try_from((shape, &arguments.text))?);
                let kind = input.kind(column);
                let text = input.column(column);

                let mut changed = MadeText::default();
                let mut rewritten = Vec::with_capacity(usize::from(input.rows()));
                if kind == CellKind::Symbol {
                    let symbols = resources.symbols();
                    let input_words = u64::from(TextCount::from(&*symbols));
                    for row in RowNumbers::try_from(input.rows())? {
                        let regex = pattern.as_ref().map_err(Clone::clone)?;
                        let raw = u64::from(text.at(row));
                        if raw >= input_words {
                            return Err(OperatorFault::ShapeMismatch);
                        }
                        let id = u32::try_from(raw)
                            .map_err(|_cause| OperatorFault::ShapeMismatch)?
                            .into();
                        let bytes = <&[u8]>::from(TextBytes::from(&symbols[id]));
                        let rewritten_text =
                            replace(regex, bytes.into(), &arguments.replacement, &mut changed);
                        let value = if rewritten_text == Rewrite::Replaced {
                            owner
                                .literals()
                                .intern(symbols, changed.0.as_slice().into())
                        } else if let TextLookup::Found(ordinary) =
                            owner.literals().find(&*symbols, bytes.into())
                        {
                            ordinary
                        } else {
                            // The source can be a reserved slot with no ordinary peer.
                            changed.0.extend_from_slice(bytes);
                            owner
                                .literals()
                                .intern(symbols, changed.0.as_slice().into())
                        };
                        rewritten.push(u64::from(u32::from(value)).into());
                    }
                } else if kind == CellKind::File {
                    let mut path_bytes = Vec::new();
                    for row in RowNumbers::try_from(input.rows())? {
                        let regex = pattern.as_ref().map_err(Clone::clone)?;
                        let cell = text.at(row);
                        if u64::from(cell) == u64::MAX {
                            return Err(OperatorFault::ShapeMismatch);
                        }
                        let frozen = resources.capture_path(cell)?;
                        path_bytes.clear();
                        path_bytes.extend_from_slice(<&[u8]>::from(TextBytes::from(&frozen)));
                        let rewritten_text = replace(
                            regex,
                            path_bytes.as_slice().into(),
                            &arguments.replacement,
                            &mut changed,
                        );
                        let symbols = resources.symbols();
                        let value = if rewritten_text == Rewrite::Replaced {
                            owner
                                .literals()
                                .intern(symbols, changed.0.as_slice().into())
                        } else {
                            owner
                                .literals()
                                .intern(symbols, path_bytes.as_slice().into())
                        };
                        rewritten.push(u64::from(u32::from(value)).into());
                    }
                } else if usize::from(input.rows()) > 0 {
                    return Err(OperatorFault::ShapeMismatch);
                } else {
                    // Empty input produces an empty rewritten column without rejecting the column kind.
                }
                writer.column(rewritten.into());
                Ok(())
            },
        )
    }
}

/// Replace literal bytes. Empty matches advance by a character for valid text and by a byte for binary words.
fn replace(
    regex: &Regex,
    input: TextBytes<'_>,
    replace_with: &LiteralText,
    output: &mut MadeText,
) -> Rewrite {
    let bytes: &[u8] = input.into();
    let replacement = replace_with.as_ref().as_bytes();
    let changed = &mut output.0;
    let mut end = 0;
    let mut replaced = Rewrite::Original;
    let mut valid_text = None;
    changed.clear();
    for found in regex.find_iter(bytes) {
        if found.is_empty()
            && bytes
                .get(found.start())
                .is_some_and(|byte| byte & 0xc0 == 0x80)
            && *valid_text.get_or_insert_with(|| std::str::from_utf8(bytes).is_ok())
        {
            continue;
        }
        if let Some(unmatched) = bytes.get(end..found.start()) {
            changed.extend_from_slice(unmatched);
        }
        changed.extend_from_slice(replacement);
        end = found.end();
        replaced = Rewrite::Replaced;
    }
    if replaced == Rewrite::Replaced
        && let Some(trailing) = bytes.get(end..)
    {
        changed.extend_from_slice(trailing);
    }
    replaced
}
item!(
    ReplaceItem,
    Replace,
    ReplaceArguments,
    |arguments: &ReplaceArguments, _| {
        Ok(
            crate::kernels::concepts::recipe::types::BoundOperation::Pattern(
                ByteMatcher::try_from(&arguments.pattern).map(Regex::from),
            ),
        )
    }
);
