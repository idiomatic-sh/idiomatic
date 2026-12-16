//! Catalog and execution behavior for the fits-rendered operator.
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::fits_rendered_kernel::interface::FitsRenderedKernelServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::line_fit::schema::{LineFit, LineWidth, RenderedLine};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::FitsRenderedArguments;
use instrumentation::Instruments as _;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
/// The input steps read by this call, in written order.
fn inputs(arguments: &FitsRenderedArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(_: &FitsRenderedArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(<&Shape>::try_from(InputShapes(shapes))?.clone())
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

                let output_columns = input.all_columns()?;
                let texts = input.cursors(&Vec::from(DeclaredFieldIndices::try_from((
                    shape,
                    arguments.texts.as_slice(),
                ))?));
                let span = input.column(ColumnNumber::from(DeclaredFieldIndex::try_from((
                    shape,
                    &arguments.span,
                ))?));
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
                    if LineFit::try_from(RenderedLine {
                        text: rendered.chars(),
                        prefix: prefix.chars(),
                        maximum: LineWidth(max),
                        tab: LineWidth(tab),
                    })? == LineFit::Within
                    {
                        writer.project_row(ProjectedRow::from((&output_columns, at)));
                    }
                }
                Ok(())
            },
        )
    }
}

item!(FitsRenderedItem, FitsRendered, FitsRenderedArguments);
