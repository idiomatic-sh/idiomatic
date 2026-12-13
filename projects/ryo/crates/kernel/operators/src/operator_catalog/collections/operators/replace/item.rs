//! Arguments of the replace operator.
use crate::compare::types::LiteralText;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::interface::Resources;

/// `replace`: every input row with a text column's matches of a pattern replaced.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReplaceArguments {
    /// The rows.
    pub from: StepNumber,
    /// The text column.
    pub text: ryo_table::ColumnName,
    /// The pattern.
    pub pattern: LiteralText,
    /// What each match is replaced with.
    pub replacement: LiteralText,
    /// The column the result is written to.
    pub output: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &ReplaceArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &ReplaceArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(shapes
        .primary()?
        .append_fields([arguments.output.field(CellKind::Symbol)]))
}

/// Whether the matcher emitted a replacement for this source spelling.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rewrite {
    /// The input spelling contains no match.
    Original,
    /// The replacement bytes are in the reusable output buffer.
    Replaced,
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::ReplaceKernel for Owner
{
    type Arguments = ReplaceArguments;
    /// Append rewritten text IDs through the current worker dictionary.
    fn replace(
        &self,
        arguments: &ReplaceArguments,
        pattern: &Result<regex::bytes::Regex, OperatorFault>,
        input: &impl ryo_table::TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl ryo_table::TableWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use ryo_symbols::{Intern as _, Lookup as _};
                use ryo_table::ColumnRead as _;
                let column = shape.ordinal(&arguments.text)?;
                let text = input.column(column);
                let symbols = resources.symbols();
                let input_words = u64::from(symbols.count());
                let mut changed = crate::compare::types::MadeText::default();
                let mut rewritten = Vec::with_capacity(usize::from(input.rows()));
                for row in input.rows().row_numbers()? {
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
                    let bytes = <&[u8]>::from(symbols.text(id));
                    let rewritten_text =
                        replace(regex, bytes.into(), &arguments.replacement, &mut changed);
                    let value = if rewritten_text == Rewrite::Replaced {
                        symbols.intern(changed.0.as_slice().into())
                    } else if let ryo_symbols::TextLookup::Found(ordinary) =
                        symbols.find(bytes.into())
                    {
                        ordinary
                    } else {
                        // The source can be a reserved slot with no ordinary peer.
                        changed.0.extend_from_slice(bytes);
                        symbols.intern(changed.0.as_slice().into())
                    };
                    rewritten.push(u64::from(u32::from(value)).into());
                }
                writer.column(rewritten);
                Ok(())
            })
    }
}

/// Replace literal bytes. Empty matches advance by a character for valid text and by a byte for binary words.
fn replace(
    regex: &regex::bytes::Regex,
    input: ryo_symbols::TextBytes<'_>,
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
    Replace,
    ReplaceArguments,
    |arguments: &ReplaceArguments, _, _| {
        Ok(
            crate::kernels::concepts::recipe::types::BoundOperation::Pattern(
                crate::kernels::concepts::binding::service::compile(&arguments.pattern),
            ),
        )
    }
);
