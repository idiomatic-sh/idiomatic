//! Visit matching source ranges using the current file dictionary and row sink.
use super::types::{OccurrenceRow, SourceInterval};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SourceMatchesArguments;
use regex::bytes::Regex;

/// Borrowed pattern, dictionary and destination for one source interval.
pub(crate) struct OccurrenceSinkService<'a, File, Emit> {
    /// The already-compiled pattern in the prepared step.
    pub(crate) regex: &'a Regex,
    /// The active file's dictionary.
    pub(crate) resources: &'a mut File,
    /// The consumer of the matching output row.
    pub(crate) emit: Emit,
}

/// Visit matching source ranges using the current file dictionary and row sink.
pub(crate) trait OccurrenceSinkServicePort {
    /// Deliver in match order, stopping immediately if the sink rejects the row.
    fn occurrences(
        self,
        arguments: &SourceMatchesArguments,
        search: SourceInterval<'_>,
        row: OccurrenceRow<'_>,
    ) -> Result<(), OperatorFault>;
}

impl<'a, File, Emit> From<(&'a Regex, &'a mut File, Emit)>
    for OccurrenceSinkService<'a, File, Emit>
{
    fn from((regex, resources, emit): (&'a Regex, &'a mut File, Emit)) -> Self {
        Self {
            regex,
            resources,
            emit,
        }
    }
}
