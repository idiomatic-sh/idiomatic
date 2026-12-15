//! Catalog and execution behavior for the fits-rendered operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::StepInputs;

use crate::operator_catalog::types::FitsRenderedArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &FitsRenderedArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::first;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(_: &FitsRenderedArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(first(shapes)?.clone())
}

/// Width in terminal display columns.
#[derive(Clone, Copy)]
pub(super) struct LineWidth(pub usize);

/// Result of checking a rendered line against its configured width.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LineFit {
    /// Every rendered line fits the configured width.
    Within,
    /// A line crosses the width limit.
    Exceeds,
}

/// Check the rendered characters after the already-written source prefix.
pub(super) fn fits(
    text: std::str::Chars<'_>,
    prefix: std::str::Chars<'_>,
    maximum: LineWidth,
    tab: LineWidth,
) -> Result<LineFit, OperatorFault> {
    use unicode_width::UnicodeWidthChar as _;
    let tab = std::num::NonZeroUsize::new(tab.0).ok_or(OperatorFault::WrongOperation)?;
    let mut column = 0_usize;
    for (characters, rendered) in [(prefix, false), (text, true)] {
        for character in characters {
            if rendered && matches!(character, '\r' | '\n') {
                column = 0;
            } else if character == '\t' {
                column = column.saturating_add(tab.get() - column % tab);
            } else {
                column = column.saturating_add(character.width().unwrap_or(0));
            }
            if column > maximum.0 {
                return Ok(LineFit::Exceeds);
            }
        }
    }
    Ok(LineFit::Within)
}

impl<'scan, Session>
    crate::kernels::concepts::fits_rendered_kernel::interface::FitsRenderedKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = FitsRenderedArguments;
    /// Render each row at its source position and forward rows within the configured display width.
    fn fits_rendered(
        &mut self,
        arguments: &FitsRenderedArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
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
        let symbols = resources.words();
        let file = resources.source();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                use crate::operator_catalog::concepts::columns::service::{
                    all_columns, cursors, ordinal, ordinals, row_numbers,
                };

                use ryo_table::column_read::interface::ColumnReadServicePort as _;
                let raw = <&[u8]>::from(file);
                let _source =
                    std::str::from_utf8(raw).map_err(|_invalid| OperatorFault::SourceNotText)?;
                let max = usize::try_from(i64::from(arguments.max_line))
                    .map_err(|_invalid| OperatorFault::WrongBinding)?;
                let tab = usize::try_from(i64::from(arguments.tab_width))
                    .map_err(|_invalid| OperatorFault::WrongBinding)?;
                if tab == 0 {
                    return Err(OperatorFault::WrongBinding);
                }
                if arguments.literals.len() != arguments.texts.len().saturating_add(1) {
                    return Err(OperatorFault::ShapeMismatch);
                }
                let output_columns = all_columns(input)?;
                let texts = cursors(input, &ordinals(shape, &arguments.texts)?);
                let span = input.column(ordinal(shape, &arguments.span)?);
                let mut rendered = String::new();
                for at in row_numbers(input.rows())? {
                    rendered.clear();

                    for (lit, col) in arguments.literals.iter().zip(&texts) {
                        rendered.push_str(lit.as_ref());
                        let id = u32::try_from(u64::from(col.at(at)))
                            .map_err(|_invalid| OperatorFault::ShapeMismatch)?;
                        if u64::from(id)
                            >= u64::from(ryo_symbols::lookup::types::TextCount::from(symbols))
                        {
                            return Err(OperatorFault::ShapeMismatch);
                        }
                        let text = ryo_symbols::lookup::types::TextBytes::from(&symbols[id.into()]);
                        rendered.push_str(&String::from_utf8_lossy(text.into()));
                    }
                    if let Some(lit) = arguments.literals.last() {
                        rendered.push_str(lit.as_ref());
                    }
                    let word = u64::from(span.at(at));
                    let start = usize::try_from(word >> u32::BITS)
                        .map_err(|_invalid| OperatorFault::InvalidSpan)?;
                    let end = usize::try_from(word & u64::from(u32::MAX))
                        .map_err(|_invalid| OperatorFault::InvalidSpan)?;

                    let Some(before) = raw.get(..start) else {
                        return Err(OperatorFault::InvalidSpan);
                    };
                    let Some(region) = raw.get(start..end) else {
                        return Err(OperatorFault::InvalidSpan);
                    };
                    let _region = std::str::from_utf8(region)
                        .map_err(|_invalid| OperatorFault::InvalidSpan)?;
                    let newline = before
                        .iter()
                        .rposition(|byte| matches!(byte, b'\r' | b'\n'));
                    let Some(prefix) = before.get(newline.map_or(0, |offset| offset + 1)..) else {
                        return Err(OperatorFault::InvalidSpan);
                    };
                    let prefix = std::str::from_utf8(prefix)
                        .map_err(|_invalid| OperatorFault::InvalidSpan)?;
                    if fits(
                        rendered.chars(),
                        prefix.chars(),
                        LineWidth(max),
                        LineWidth(tab),
                    )? == LineFit::Within
                    {
                        crate::operator_catalog::concepts::columns::service::selected(
                            writer,
                            input,
                            &output_columns,
                            at,
                        );
                    }
                }
                Ok(())
            },
        )
    }
}

item!(FitsRenderedItem, FitsRendered, FitsRenderedArguments);
