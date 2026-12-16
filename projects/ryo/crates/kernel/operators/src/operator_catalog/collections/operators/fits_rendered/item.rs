//! Catalog and execution behavior for the fits-rendered operator.
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::fits_rendered_kernel::interface::FitsRenderedKernelServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices,
};
use crate::operator_catalog::concepts::columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::FitsRenderedArguments;
use instrumentation::Instruments as _;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use std::num::NonZeroUsize;
use std::str::Chars;
use unicode_width::UnicodeWidthChar as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &FitsRenderedArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(_: &FitsRenderedArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(<&Shape>::try_from(InputShapes(shapes))?.clone())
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
    text: Chars<'_>,
    prefix: Chars<'_>,
    maximum: LineWidth,
    tab: LineWidth,
) -> Result<LineFit, OperatorFault> {
    let tab = NonZeroUsize::new(tab.0).ok_or(OperatorFault::WrongOperation)?;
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

impl<'scan, Session> FitsRenderedKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = FitsRenderedArguments;
    /// Render each row at its source position and forward rows within the configured display width.
    fn fits_rendered(
        &mut self,
        arguments: &FitsRenderedArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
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
                let access = column_access::new(input);
                let output_columns = access.all_columns()?;
                let texts = access.cursors(&Vec::try_from(DeclaredFieldIndices(
                    shape,
                    &arguments.texts,
                ))?);
                let span = input.column(ColumnNumber::try_from(DeclaredFieldIndex(
                    shape,
                    &arguments.span,
                ))?);
                let mut rendered = String::new();
                for at in RowNumbers::try_from(input.rows())? {
                    rendered.clear();

                    for (lit, col) in arguments.literals.iter().zip(&texts) {
                        rendered.push_str(lit.as_ref());
                        let id = u32::try_from(u64::from(col.at(at)))
                            .map_err(|_invalid| OperatorFault::ShapeMismatch)?;
                        if u64::from(id) >= u64::from(TextCount::from(symbols)) {
                            return Err(OperatorFault::ShapeMismatch);
                        }
                        let text = TextBytes::from(&symbols[id.into()]);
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
                        writer.project_row(access.selected(&output_columns, at));
                    }
                }
                Ok(())
            },
        )
    }
}

item!(FitsRenderedItem, FitsRendered, FitsRenderedArguments);
