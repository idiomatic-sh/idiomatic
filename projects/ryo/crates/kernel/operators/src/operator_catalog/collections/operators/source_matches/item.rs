//! Arguments of the source-matches operator.
use crate::compare::types::LiteralText;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::arguments::types::{CapturedText, OptionalColumn};
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::interface::Resources;

/// `source-matches`: every match of a pattern in the source text of a row's span, with the columns the
/// query asks for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SourceMatchesArguments {
    /// The rows.
    pub from: StepNumber,
    /// The span searched.
    pub span: ryo_table::ColumnName,
    /// The column of the span's first line.
    pub base_line: OptionalColumn,
    /// The pattern.
    pub pattern: LiteralText,
    /// The column a match's span is written to.
    pub output: ryo_table::ColumnName,
    /// The column a match's line is written to.
    pub line_output: OptionalColumn,
    /// The capture group read.
    pub capture: OptionalColumn,
    /// The column the capture's span is written to.
    pub capture_output: OptionalColumn,
    /// The column the capture's text is written to.
    pub capture_text_output: OptionalColumn,
    /// The column the capture's line is written to.
    pub capture_line_output: OptionalColumn,
    /// `capture-texts`: further capture groups, each group's text written to its column ("" when the group
    /// took no part in the match), in the order written.
    pub capture_texts: Vec<CapturedText>,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &SourceMatchesArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use super::types::{FollowingByte, MatchRange, OccurrenceRow, Search};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::service::columns;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SourceMatchesArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let mut output = columns(shapes.primary()?).to_vec();
    append_outputs(arguments, |name, kind| output.push(name.field(kind)))?;
    Ok(output.into())
}

/// Visit each appended field in its declared physical order.
pub(super) fn append_outputs(
    arguments: &SourceMatchesArguments,
    mut each: impl FnMut(&ryo_table::ColumnName, CellKind),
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

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::SourceMatchesKernel for Owner
{
    type Arguments = SourceMatchesArguments;
    /// Search the checked span in each input row and publish matches in physical order.
    fn source_matches(
        &self,
        arguments: &SourceMatchesArguments,
        pattern: &Result<regex::bytes::Regex, OperatorFault>,
        source: &impl ryo_table::TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use ryo_table::ColumnRead as _;
                if usize::from(source.rows()) > 0 {
                    validate_outputs(arguments)?;
                }
                let span_column = shape.ordinal(&arguments.span)?;
                let span = source.column(span_column);
                let base_line = match &arguments.base_line {
                    OptionalColumn::Written(name) => Some(source.column(shape.ordinal(name)?)),
                    OptionalColumn::Unwritten => None,
                };
                let output_columns = source.all_columns()?;
                let mut generated = Vec::new();
                append_outputs(arguments, |_, kind| generated.push(kind))?;
                let mut row = vec![ryo_table::CellWord::default(); generated.len()];
                let mut text = Vec::new();
                for at in source.rows().row_numbers()? {
                    if source.kind(span_column) != CellKind::Span {
                        return Err(OperatorFault::ShapeMismatch);
                    }
                    let word = u64::from(span.at(at));
                    if word == u64::MAX
                        || word
                            == ((u64::from(u32::from(ryo_table::NO_SPAN.start)) << u32::BITS)
                                | u64::from(u32::from(ryo_table::NO_SPAN.end)))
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
                    // Resources lends source bytes and the mutable dictionary through the same owner.
                    text.clear();
                    text.extend_from_slice(interval);
                    let line = base_line
                        .as_ref()
                        .map_or(0, |cursor| u64::from(cursor.at(at)));
                    row.fill(ryo_table::CellWord::default());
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
                        resources.symbols(),
                        |matched| {
                            writer.with_fields(
                                source,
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
                            );
                            Ok(())
                        },
                    )?;
                }
                Ok(())
            })
    }
}

/// Reject capture-dependent outputs on the first row before reading its physical span.
fn validate_outputs(arguments: &SourceMatchesArguments) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::arguments::types::OptionalColumn::{Unwritten, Written};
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
    start: ryo_table::Count,
    range: &MatchRange,
) -> Result<ryo_table::CellWord, OperatorFault> {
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
    symbols: &mut impl ryo_symbols::Intern,
    mut emit: impl FnMut(&[ryo_table::CellWord]) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::arguments::types::OptionalColumn::{Unwritten, Written};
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
    let mut line_at = |distance: ryo_table::Count| {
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
        Ok::<_, OperatorFault>(ryo_table::CellWord::from(line))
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
                append(u64::from(u32::from(symbols.intern(group.as_bytes().into()))).into())?;
            }
            if capture_line {
                append(line_at(group.start().into())?)?;
            }
        }
        for group_output in &arguments.capture_texts {
            let bytes = matched
                .name(group_output.group.as_ref())
                .map_or(&[][..], |value| value.as_bytes());
            append(u64::from(u32::from(symbols.intern(bytes.into()))).into())?;
        }
        emit(output)?;
    }
    Ok(())
}

item!(
    SourceMatches,
    SourceMatchesArguments,
    |arguments: &SourceMatchesArguments, _, _| {
        Ok(
            crate::kernels::concepts::recipe::types::BoundOperation::Pattern(
                crate::kernels::concepts::binding::service::compile(&arguments.pattern),
            ),
        )
    }
);
