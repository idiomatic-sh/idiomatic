//! Catalog and execution behavior for the source-matches operator.
use super::types::MatchField;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::recipe_binding::schema::ByteMatcher;
use crate::kernels::concepts::source_matches_kernel::interface::SourceMatchesKernelServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::concepts::unary_binding::interface::{OccurrenceSink, UnaryBindingServicePort};
use crate::observation::interface::ObservationServicePort as _;
use crate::operands::types::OptionalColumn::{Unwritten, Written};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::occurrence_sink::interface::{
    OccurrenceSinkService, OccurrenceSinkServicePort,
};
use crate::operator_catalog::concepts::occurrence_sink::schema::{
    AbsoluteSpan, MatchRange, RelativeOffsets,
};
use crate::operator_catalog::concepts::occurrence_sink::types::{
    FollowingByte, OccurrenceRow, SourceInterval,
};
use crate::operator_catalog::concepts::paired_columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SourceMatchesArguments;
use instrumentation::Instruments as _;
use regex::bytes::Regex;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Count, ShapeColumn};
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
        let io = self.active_io();
        let source = io.source;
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
                    let bytes = <&[u8]>::from(io.resources.source());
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
                        &mut *io.resources,
                        |matched: &[CellWord]| {
                            io.writer.project_row(ProjectedRow::from((
                                &output_columns,
                                at,
                                ProjectedRow {
                                    kinds: generated.iter().copied(),
                                    values: (0..generated.len()).map(|index| {
                                        matched.get(index).copied().unwrap_or_default()
                                    }),
                                },
                            )));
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

impl OccurrenceSink for OccurrenceSinkService {
    type Session<'a, File: FileResourcesServicePort + 'a, Emit>
        = OccurrenceSinkService<&'a Regex, &'a mut File, Emit>
    where
        Emit: FnMut(&[CellWord]) -> Result<(), OperatorFault>;
}
impl<File: FileResourcesServicePort, Emit: FnMut(&[CellWord]) -> Result<(), OperatorFault>>
    OccurrenceSinkServicePort for OccurrenceSinkService<&Regex, &mut File, Emit>
{
    fn occurrences(
        mut self,
        arguments: &SourceMatchesArguments,
        search: SourceInterval<'_>,
        row: OccurrenceRow<'_>,
    ) -> Result<(), OperatorFault> {
        let regex = self.regex;
        let resources = self.resources;
        let line_output = matches!(arguments.line_output, Written(_));
        let capture_line = matches!(arguments.capture_line_output, Written(_));
        let capture_text = matches!(arguments.capture_text_output, Written(_));
        let capture = match &arguments.capture {
            Unwritten => None,
            Written(name) => Some(
                regex
                    .capture_names()
                    .position(|group| group == Some(name.as_ref()))
                    .ok_or_else(|| {
                        OperatorFault::MissingCapture(Box::new(name.as_ref().to_owned().into()))
                    })?,
            ),
        };
        let text: &[u8] = search.text.into();
        let mut previous = 0;
        let mut line = u64::from(search.line);
        let mut line_at = |distance: Count| {
            let to = usize::from(distance);
            let Some(slice) = text.get(previous..to) else {
                return Err(OperatorFault::InvalidSourceMatchSpan);
            };
            for (index, &byte) in slice.iter().enumerate() {
                if byte == b'\n'
                    || byte == b'\r'
                        && !text
                            .get(previous + index + 1)
                            .map_or(search.following == FollowingByte::LineFeed, |next| {
                                *next == b'\n'
                            })
                {
                    let Some(next_line) = line.checked_add(1) else {
                        return Err(OperatorFault::InvalidSourceMatchSpan);
                    };
                    line = next_line;
                }
            }
            previous = to;
            Ok::<_, OperatorFault>(CellWord::from(line))
        };
        let absolute = |range| {
            AbsoluteSpan::try_from(MatchRange(search.start, RelativeOffsets(range)))
                .map(CellWord::from)
        };
        for matched in regex.captures_iter(text) {
            let Some(whole) = matched.get(0) else {
                return Err(OperatorFault::InvalidSourceMatchSpan);
            };
            let group = match capture {
                Some(index) => {
                    let Some(group) = matched.get(index) else {
                        continue;
                    };
                    Some(group)
                }
                None => None,
            };
            let Some(rest) = row.fields.get_mut(usize::from(row.prefix)..) else {
                return Err(OperatorFault::ShapeMismatch);
            };
            let mut fields = rest.iter_mut();
            let mut append = |word| {
                let Some(slot) = fields.next() else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                *slot = word;
                Ok::<_, OperatorFault>(())
            };
            append(absolute(whole.range())?)?;
            if line_output {
                append(line_at(whole.start().into())?)?;
            }
            if let Some(group) = group {
                append(absolute(group.range())?)?;
                if capture_text {
                    append(
                        u64::from(u32::from(resources.intern_word(group.as_bytes().into()))).into(),
                    )?;
                }
                if capture_line {
                    append(line_at(group.start().into())?)?;
                }
            }
            for group_output in &arguments.capture_texts {
                let bytes = matched
                    .name(group_output.group.as_ref())
                    .map_or(&[][..], |value| value.as_bytes());
                append(u64::from(u32::from(resources.intern_word(bytes.into()))).into())?;
            }
            (self.emit)(row.fields)?;
        }
        Ok(())
    }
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
