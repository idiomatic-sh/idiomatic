//! Visit matching source ranges using the current file dictionary and row sink.
use super::types::{OccurrenceRow, SourceInterval};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SourceMatchesArguments;
use regex::bytes::Regex;

/// Borrowed pattern, dictionary and destination for one source interval.
#[derive(Clone, Copy, Debug)]
pub struct OccurrenceSinkService<Pattern = (), File = (), Emit = ()> {
    /// The already-compiled pattern in the prepared step.
    pub(crate) regex: Pattern,
    /// The active file's dictionary.
    pub(crate) resources: File,
    /// The consumer of the matching output row.
    pub(crate) emit: Emit,
}

/// Visit matching source ranges using the current file dictionary and row sink.
pub trait OccurrenceSinkServicePort {
    /// Deliver in match order, stopping immediately if the sink rejects the row.
    /// # Errors
    /// Returns invalid source, capture and writer failures.
    fn occurrences(
        self,
        arguments: &SourceMatchesArguments,
        search: SourceInterval<'_>,
        row: OccurrenceRow<'_>,
    ) -> Result<(), OperatorFault>;
}

impl Default for OccurrenceSinkService {
    fn default() -> Self {
        Self {
            regex: (),
            resources: (),
            emit: (),
        }
    }
}

// The worker selects this stateless implementation via its associated session.
// Only the live inputs need storage, regardless of which policy issued the loan.
impl<'a, Policy, File, Emit> From<(&Policy, &'a Regex, &'a mut File, Emit)>
    for OccurrenceSinkService<&'a Regex, &'a mut File, Emit>
{
    fn from((_, regex, resources, emit): (&Policy, &'a Regex, &'a mut File, Emit)) -> Self {
        Self {
            regex,
            resources,
            emit,
        }
    }
}
