//! Construct the syntax component for one worker.

use ryo_language::walk::interface::SyntaxServicePort;

/// Bind vocabulary measurement and the node encoder at registration.
pub(crate) fn new<I, C>(
    instruments: I,
    cells: C,
    lookup: impl ryo_language::TreeLookup,
    labels: crate::domain::labels::service::LabelsService,
    fixed: fn() -> ryo_language::FixedNames,
) -> impl SyntaxServicePort + Clone + Send + Sync + 'static
where
    I: ryo_language::Instruments,
    C: ryo_language::Cells + Clone + Send + Sync + 'static,
{
    super::service::SyntaxService::new(instruments, cells, lookup, labels, fixed)
}
