//! Construct the expansion_marks service with worker dependencies.
use super::interface::ExpansionMarksServicePort;
use super::service::ExpansionMarksService;
use crate::author::concepts::element_reads::interface::ElementReadsServicePort;
use instrumentation::Instruments;

/// Retain the supplied dependencies for this worker.
pub fn new<I, R>(instruments: I, reads: R) -> impl ExpansionMarksServicePort
where
    I: Instruments,
    R: ElementReadsServicePort,
{
    ExpansionMarksService::new(instruments, reads)
}
