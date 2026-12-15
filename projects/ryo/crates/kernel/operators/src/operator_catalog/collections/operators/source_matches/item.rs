//! Catalog and execution behavior for the source-matches operator.
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use instrumentation::Instruments as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

use crate::operands::types::OptionalColumn;
use crate::operands::types::StepInputs;
use crate::run::concepts::resources::interface::Resources;

use crate::operator_catalog::types::SourceMatchesArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SourceMatchesArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use super::types::{FollowingByte, MatchRange, OccurrenceRow, Search};
use crate::operator_catalog::concepts::columns::service::{field, first};
use crate::operator_catalog::errors::OperatorFault;

use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SourceMatchesArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let mut output = first(shapes)?.as_ref().to_vec();
    append_outputs(arguments, |name, kind| output.push(field(name, kind)))?;
    Ok(output.into())
}

/// Visit each appended field in its declared physical order.
fn append_outputs(
    arguments: &SourceMatchesArguments,
    mut each: impl FnMut(&ryo_table::table::types::ColumnName, CellKind),
) -> Result<(), OperatorFault> {
    each(&arguments.output, CellKind::Span);
    let mut add = |name: &OptionalColumn, kind| {
        if let OptionalColumn::Written(name) = name {
            each(name, kind);
        }
    };
    add(&arguments.line_output, CellKind::Number);
    if let OptionalColumn::Written(_) = arguments.capture {
        if matches!(arguments.capture_output, OptionalColumn::Unwritten) {
            return Err(OperatorFault::MissingInput);
        }
        add(&arguments.capture_output, CellKind::Span);
        add(&arguments.capture_text_output, CellKind::Symbol);
        add(&arguments.capture_line_output, CellKind::Number);
    }
    for group in &arguments.capture_texts {
        each(&group.output, CellKind::Symbol);
    }
    Ok(())
}

impl<'scan, Session>
    crate::kernels::concepts::source_matches_kernel::interface::SourceMatchesKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = SourceMatchesArguments;
    /// Search the checked span in each input row and publish matches in physical order.
    fn source_matches(
        &mut self,
        arguments: &SourceMatchesArguments,
        pattern: &Result<regex::bytes::Regex, OperatorFault>,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let io = self.active_io();
        let source = io.source;
        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                use crate::operator_catalog::concepts::columns::service::{ordinal, row_numbers};
                use ryo_table::column_read::interface::ColumnReadServicePort as _;
                if usize::from(source.rows()) > 0 {
                    validate_outputs(arguments)?;
                }
                let span_column = ordinal(shape, &arguments.span)?;
                let span = source.column(span_column);
                let base_line = match &arguments.base_line {
                    OptionalColumn::Written(name) => Some(source.column(ordinal(shape, name)?)),
                    OptionalColumn::Unwritten => None,
                };
                let output_columns = source.all_columns()?;
                let mut generated = Vec::new();
                append_outputs(arguments, |_, kind| generated.push(kind))?;
                let mut row = vec![ryo_table::table::types::CellWord::default(); generated.len()];
                let mut text = Vec::new();
                for at in row_numbers(source.rows())? {
                    if source.kind(span_column) != CellKind::Span {
                        return Err(OperatorFault::ShapeMismatch);
                    }
                    let word = u64::from(span.at(at));
                    if word == u64::MAX
                        || word
                            == ((u64::from(u32::from(
                                ryo_table::table::types::ByteSpan::NO_SPAN.start,
                            )) << u32::BITS)
                                | u64::from(u32::from(
                                    ryo_table::table::types::ByteSpan::NO_SPAN.end,
                                )))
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
                    // Resources lends source bytes and the mutable dictionary through the same owner.
                    text.clear();
                    text.extend_from_slice(interval);
                    let line = base_line
                        .as_ref()
                        .map_or(0, |cursor| u64::from(cursor.at(at)));
                    row.fill(ryo_table::table::types::CellWord::default());
                    occurrences(
                        arguments,
                        pattern.as_ref().map_err(Clone::clone)?,
                        Search {
                            start: start.into(),
                            text: text.as_slice().into(),
                            following: if bytes.get(end) == Some(&b'\n') {
                                FollowingByte::LineFeed
                            } else {
                                FollowingByte::Other
                            },
                            line: line.into(),
                        },
                        OccurrenceRow {
                            fields: &mut row,
                            prefix: 0_usize.into(),
                        },
                        io.resources,
                        |matched| {
                            io.writer.append(&source.with_fields(
                                &output_columns,
                                at,
                                generated.len().into(),
                                |index| {
                                    generated
                                        .get(usize::from(index))
                                        .copied()
                                        .unwrap_or(CellKind::Number)
                                },
                                |index| {
                                    matched.get(usize::from(index)).copied().unwrap_or_default()
                                },
                            ));
                            Ok(())
                        },
                    )?;
                }
                Ok(())
            },
        )
    }
}

/// Reject capture-dependent outputs on the first row before reading its physical span.
fn validate_outputs(arguments: &SourceMatchesArguments) -> Result<(), OperatorFault> {
    use crate::operands::types::OptionalColumn::{Unwritten, Written};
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

/// Pack a match only when both inclusive start and exclusive end fit the table's span words.
pub(super) fn absolute_span(
    start: ryo_table::table::types::Count,
    range: &MatchRange,
) -> Result<ryo_table::table::types::CellWord, OperatorFault> {
    let offset = |relative| {
        let Some(physical) = usize::from(start).checked_add(relative) else {
            return Err(OperatorFault::InvalidSourceMatchSpan);
        };
        u32::try_from(physical)
            .map(u64::from)
            .map_err(|_overflow| OperatorFault::InvalidSourceMatchSpan)
    };
    Ok(((offset(range.0.start)? << u32::BITS) | offset(range.0.end)?).into())
}

/// Visit accepted groups one at a time so a refused delivery stops before the next intern.
pub(super) fn occurrences(
    arguments: &SourceMatchesArguments,
    regex: &regex::bytes::Regex,
    search: Search<'_>,
    row: OccurrenceRow<'_>,
    resources: &mut impl Resources,
    mut emit: impl FnMut(&[ryo_table::table::types::CellWord]) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault> {
    use crate::operands::types::OptionalColumn::{Unwritten, Written};
    let OccurrenceRow {
        fields: output,
        prefix,
    } = row;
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
    let mut line_at = |distance: ryo_table::table::types::Count| {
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
        Ok::<_, OperatorFault>(ryo_table::table::types::CellWord::from(line))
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
        let Some(rest) = output.get_mut(usize::from(prefix)..) else {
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
        append(absolute_span(search.start, &MatchRange(whole.range()))?)?;
        if line_output {
            append(line_at(whole.start().into())?)?;
        }
        if let Some(group) = group {
            append(absolute_span(search.start, &MatchRange(group.range()))?)?;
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
        emit(output)?;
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
                crate::kernels::concepts::binding::service::compile(&arguments.pattern),
            ),
        )
    }
);
