//! Visit matching source ranges using the current file dictionary and row sink.
use super::interface::{OccurrenceSinkServicePort, OccurrenceSinkSessionServicePort};
use super::schema::{AbsoluteSpan, MatchRange, RelativeOffsets};
use super::types::{FollowingByte, OccurrenceRow, SourceInterval};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operands::types::OptionalColumn::{Unwritten, Written};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SourceMatchesArguments;
use instrumentation::Instruments;
use regex::bytes::Regex;
use ryo_table::table::types::{CellWord, Count};

/// The retained worker selection or one active loan issued by it.
#[derive(Clone)]
pub(super) struct OccurrenceSinkService<State>(State);
impl<I: Instruments> OccurrenceSinkService<I> {
    /// Install the worker's selections.
    pub(super) const fn new(instruments: I) -> Self {
        Self(instruments)
    }
}
impl<I: Instruments> OccurrenceSinkServicePort for OccurrenceSinkService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.0
    }
    type Session<'a, File: FileResourcesServicePort + 'a, Emit>
        = OccurrenceSinkService<OccurrenceScan<'a, I, File, Emit>>
    where
        Self: 'a,
        Emit: FnMut(&[CellWord]) -> Result<(), OperatorFault>;
}

/// Borrowed pattern, dictionary and destination for one source interval.
#[derive(Debug)]
pub(super) struct OccurrenceScan<'a, I, File, Emit> {
    /// Clock for one independently selected interval.
    instruments: &'a I,
    /// The already-compiled pattern in the prepared step.
    regex: &'a Regex,
    /// The active file's dictionary.
    resources: &'a mut File,
    /// The consumer of the matching output row.
    emit: Emit,
}

impl<'a, I: Instruments, P: OccurrenceSinkServicePort<Kit = I>, File, Emit>
    From<(&'a P, &'a Regex, &'a mut File, Emit)>
    for OccurrenceSinkService<OccurrenceScan<'a, I, File, Emit>>
{
    fn from((owner, regex, resources, emit): (&'a P, &'a Regex, &'a mut File, Emit)) -> Self {
        Self(OccurrenceScan {
            instruments: owner.observer(),
            regex,
            resources,
            emit,
        })
    }
}

impl<
    I: Instruments,
    File: FileResourcesServicePort,
    Emit: FnMut(&[CellWord]) -> Result<(), OperatorFault>,
> OccurrenceSinkSessionServicePort for OccurrenceSinkService<OccurrenceScan<'_, I, File, Emit>>
{
    fn occurrences(
        mut self,
        arguments: &SourceMatchesArguments,
        search: SourceInterval<'_>,
        row: OccurrenceRow<'_>,
    ) -> Result<(), OperatorFault> {
        self.0.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::), stringify!(occurrences)).into(),
            || {
                let regex = self.0.regex;
                let resources = self.0.resources;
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
                                OperatorFault::MissingCapture(Box::new(
                                    name.as_ref().to_owned().into(),
                                ))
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
                        *fields.next().ok_or(OperatorFault::ShapeMismatch)? = word;
                        Ok::<_, OperatorFault>(())
                    };
                    append(absolute(whole.range())?)?;
                    if line_output {
                        append(line_at(whole.start().into())?)?;
                    }
                    if let Some(group) = group {
                        append(absolute(group.range())?)?;
                        if capture_text {
                            let id = resources.intern_word(group.as_bytes().into());
                            append(u64::from(u32::from(id)).into())?;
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
                    (self.0.emit)(row.fields)?;
                }
                Ok(())
            },
        )
    }
}
