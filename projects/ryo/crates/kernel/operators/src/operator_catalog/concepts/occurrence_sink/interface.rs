//! Visit matching source ranges using the current file dictionary and row sink.
use super::types::{OccurrenceRow, SourceInterval};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SourceMatchesArguments;
use instrumentation::Instruments;
use regex::bytes::Regex;
use ryo_table::table::types::CellWord;

/// Bind the worker's source occurrence strategy to one output callback.
pub trait OccurrenceSinkServicePort: Sized {
    /// Instrumentation retained by this policy.
    type Kit: Instruments;
    /// Borrow the recorder for measurements at the operation boundary.
    fn observer(&self) -> &Self::Kit;

    /// The compiled expression and file are borrowed for one row.
    type Session<'a, File: FileResourcesServicePort + 'a, Emit>: OccurrenceSinkSessionServicePort
        + From<(&'a Self, &'a Regex, &'a mut File, Emit)>
    where
        Self: 'a,
        Emit: FnMut(&[CellWord]) -> Result<(), OperatorFault>;
}

/// Visit matching source ranges using the current file dictionary and row sink.
pub trait OccurrenceSinkSessionServicePort {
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
