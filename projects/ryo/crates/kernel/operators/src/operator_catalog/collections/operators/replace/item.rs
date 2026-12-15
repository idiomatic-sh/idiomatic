//! Catalog and execution behavior for the replace operator.
use crate::compare::types::LiteralText;
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::StepInputs;

use crate::operator_catalog::types::ReplaceArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &ReplaceArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &ReplaceArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [field(&arguments.output, CellKind::Symbol)],
    ))
}

/// Whether the matcher emitted a replacement for this source spelling.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rewrite {
    /// The input spelling contains no match.
    Original,
    /// The replacement bytes are in the reusable output buffer.
    Replaced,
}

use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
impl<'scan, Session> crate::kernels::concepts::replace_kernel::interface::ReplaceKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
    Session::Writer: ryo_table::table_write::interface::TableWriteServicePort,
{
    type Arguments = ReplaceArguments;
    /// Append rewritten text IDs through the current worker dictionary.
    fn replace(
        &mut self,
        arguments: &ReplaceArguments,
        pattern: &Result<regex::bytes::Regex, OperatorFault>,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        use crate::compare::concepts::binding_words::interface::BindingWordsServicePort as _;
        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
        use crate::run::concepts::resources::interface::Resources as _;
        use instrumentation::Instruments as _;
        use ryo_table::stored_read::interface::StoredReadServicePort as _;
        use ryo_table::table_columns::interface::TableColumnsServicePort as _;
        use ryo_table::table_write::interface::TableWriteServicePort as _;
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
                let column = ordinal(shape, &arguments.text)?;
                let text = input.column(column);

                let input_words = u64::from(ryo_symbols::lookup::types::TextCount::from(&*symbols));
                let mut changed = crate::compare::types::MadeText::default();
                let mut rewritten = Vec::with_capacity(usize::from(input.rows()));
                for row in row_numbers(input.rows())? {
                    if input.kind(column) != CellKind::Symbol {
                        return Err(OperatorFault::ShapeMismatch);
                    }
                    let regex = pattern.as_ref().map_err(Clone::clone)?;
                    let raw = u64::from(text.at(row));
                    if raw >= input_words {
                        return Err(OperatorFault::ShapeMismatch);
                    }
                    let id = u32::try_from(raw)
                        .map_err(|_cause| OperatorFault::ShapeMismatch)?
                        .into();
                    let bytes =
                        <&[u8]>::from(ryo_symbols::lookup::types::TextBytes::from(&symbols[id]));
                    let rewritten_text =
                        replace(regex, bytes.into(), &arguments.replacement, &mut changed);
                    let value = if rewritten_text == Rewrite::Replaced {
                        owner
                            .literals()
                            .intern(symbols, changed.0.as_slice().into())
                    } else if let ryo_symbols::lookup::types::TextLookup::Found(ordinary) =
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
                writer.column(rewritten);
                Ok(())
            },
        )
    }
}

/// Replace literal bytes. Empty matches advance by a character for valid text and by a byte for binary words.
fn replace(
    regex: &regex::bytes::Regex,
    input: ryo_symbols::lookup::types::TextBytes<'_>,
    replace_with: &LiteralText,
    output: &mut crate::compare::types::MadeText,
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
                crate::kernels::concepts::binding::service::compile(&arguments.pattern),
            ),
        )
    }
);
