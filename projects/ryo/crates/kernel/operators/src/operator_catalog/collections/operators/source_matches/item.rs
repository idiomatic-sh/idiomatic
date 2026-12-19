//! Catalog and execution behavior for the source-matches operator.
use super::types::MatchField;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::recipe_binding::schema::ByteMatcher;
use crate::kernels::concepts::source_matches_kernel::interface::SourceMatchesKernelServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::observation::interface::ObservationServicePort as _;
use crate::operands::types::OptionalColumn::{Unwritten, Written};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort as OccurrenceSink;
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkSessionServicePort as _;
use crate::operator_catalog::concepts::occurrence_sink::types::{
    FollowingByte, OccurrenceRow, SourceInterval,
};
use crate::operator_catalog::concepts::paired_columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::InternalRow;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SourceMatchesArguments;
use instrumentation::Instruments as _;
use regex::bytes::Regex;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SourceMatchesArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SourceMatchesArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let mut output = <&Shape>::try_from(InputShapes(shapes))?.as_ref().to_vec();
    output.extend(
        outputs(arguments)?.map(|MatchField(name, kind)| ShapeColumn {
            name: name.clone(),
            kind,
        }),
    );
    Ok(output.into())
}

/// Describe each appended field in its declared physical order.
fn outputs(
    arguments: &SourceMatchesArguments,
) -> Result<impl Iterator<Item = MatchField<'_>>, OperatorFault> {
    let capture = matches!(arguments.capture, Written(_));
    if capture && matches!(arguments.capture_output, Unwritten) {
        return Err(OperatorFault::MissingInput);
    }
    let optional = [
        (&arguments.line_output, CellKind::Number, true),
        (&arguments.capture_output, CellKind::Span, capture),
        (&arguments.capture_text_output, CellKind::Symbol, capture),
        (&arguments.capture_line_output, CellKind::Number, capture),
    ];
    Ok(
        std::iter::once(MatchField(&arguments.output, CellKind::Span))
            .chain(
                optional
                    .into_iter()
                    .filter_map(|(field, kind, enabled)| match field {
                        Written(name) if enabled => Some(MatchField(name, kind)),
                        Written(_) | Unwritten => None,
                    }),
            )
            .chain(
                arguments
                    .capture_texts
                    .iter()
                    .map(|group| MatchField(&group.output, CellKind::Symbol)),
            ),
    )
}

impl<'scan, Session> SourceMatchesKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = SourceMatchesArguments;
    /// Search the checked span in each input row and publish matches in physical order.
    fn source_matches(
        &mut self,
        arguments: &SourceMatchesArguments,
        pattern: &Result<Regex, OperatorFault>,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let (source, resources, writer) = self.active_io();
        let observer = owner.operation_observer();
        observer.measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                if usize::from(source.rows()) > 0 {
                    validate_outputs(arguments)?;
                }
                let span_column =
                    ColumnNumber::from(DeclaredFieldIndex::try_from((shape, &arguments.span))?);
                let span = source.column(span_column);
                let base_line = match &arguments.base_line {
                    Written(name) => Some(source.column(ColumnNumber::from(
                        DeclaredFieldIndex::try_from((shape, name))?,
                    ))),
                    Unwritten => None,
                };

                let output_columns = source.all_columns()?;
                let generated: Vec<_> = outputs(arguments)?
                    .map(|MatchField(_, kind)| kind)
                    .collect();
                let mut row = vec![CellWord::default(); generated.len()];
                let mut text = Vec::new();
                for at in RowNumbers::try_from(source.rows())? {
                    if source.kind(span_column) != CellKind::Span {
                        return Err(OperatorFault::ShapeMismatch);
                    }
                    let word = u64::from(span.at(at));
                    if word == u64::MAX
                        || word
                            == ((u64::from(u32::from(ByteSpan::NO_SPAN.start)) << u32::BITS)
                                | u64::from(u32::from(ByteSpan::NO_SPAN.end)))
                    {
                        continue;
                    }
                    let start = usize::try_from(word >> u32::BITS)
                        .map_err(|_cause| OperatorFault::InvalidSourceMatchSpan)?;
                    let end = usize::try_from(word & u64::from(u32::MAX))
                        .map_err(|_cause| OperatorFault::InvalidSourceMatchSpan)?;
                    let bytes = <&[u8]>::from(resources.source());
                    let Some(interval) = bytes.get(start..end) else {
                        return Err(OperatorFault::InvalidSourceMatchSpan);
                    };
                    // FileResourcesServicePort lends source bytes and the mutable dictionary through the same owner.
                    text.clear();
                    text.extend_from_slice(interval);
                    let line = base_line
                        .as_ref()
                        .map_or(0, |cursor| u64::from(cursor.at(at)));
                    row.fill(CellWord::default());
                    let search = SourceInterval {
                        start: start.into(),
                        text: text.as_slice().into(),
                        following: if bytes.get(end) == Some(&b'\n') {
                            FollowingByte::LineFeed
                        } else {
                            FollowingByte::Other
                        },
                        line: line.into(),
                    };
                    let sink_inputs = (
                        owner.occurrence_sink(),
                        pattern.as_ref().map_err(Clone::clone)?,
                        &mut *resources,
                        |matched: &[CellWord]| {
                            writer.project_row(InternalRow::from((
                                InternalRow::from((&output_columns, at)).0,
                                ProjectedRow {
                                    kinds: generated.iter().copied(),
                                    values: (0..generated.len()).map(|index| {
                                        matched.get(index).copied().unwrap_or_default()
                                    }),
                                },
                            )).0);
                            Ok(())
                        },
                    );
                    let sink = <<Session::Worker as UnaryBindingServicePort>::Occurrences as OccurrenceSink>::Session::from(sink_inputs);
                    let destination = OccurrenceRow {
                        fields: &mut row,
                        prefix: 0_usize.into(),
                    };
                    observer.measure_leaf(
                        concat!(module_path!(), stringify!(::occurrences)).into(),
                        || sink.occurrences(arguments, search, destination),
                    )?;
                }
                Ok(())
            },
        )
    }
}

/// Reject capture-dependent outputs on the first row before reading its physical span.
fn validate_outputs(arguments: &SourceMatchesArguments) -> Result<(), OperatorFault> {
    let capture_line = matches!(arguments.capture_line_output, Written(_));
    let capture_text = matches!(arguments.capture_text_output, Written(_));
    if (capture_text || capture_line || matches!(arguments.capture_output, Written(_)))
        && matches!(arguments.capture, Unwritten)
        || capture_line && matches!(arguments.base_line, Unwritten)
    {
        return Err(OperatorFault::WrongOperation);
    }
    Ok(())
}

item!(
    SourceMatchesItem,
    SourceMatches,
    SourceMatchesArguments,
    |arguments: &SourceMatchesArguments, _| {
        Ok(
            crate::kernels::concepts::recipe::types::BoundOperation::Pattern(
                ByteMatcher::try_from(&arguments.pattern).map(Regex::from),
            ),
        )
    }
);
