//! Construct the syntax component for one worker.
use super::service::SyntaxService;
use crate::domain::labels::interface::LabelsServicePort;
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{Cells, FixedNames, Instruments, TreeLookup};

/// Bind vocabulary measurement and the node encoder at registration.
pub(crate) fn new<I, C>(
    instruments: I,
    cells: C,
    lookup: impl TreeLookup,
    labels: impl LabelsServicePort + Clone + Send + Sync + 'static,
    fixed: impl Into<FixedNames> + Copy + Send + Sync + 'static,
) -> impl SyntaxServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    C: Cells + Clone + Send + Sync + 'static,
{
    SyntaxService::new(instruments, cells, lookup, labels, fixed)
}
