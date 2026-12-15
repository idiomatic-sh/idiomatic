//! Construct the worker's vocabulary service.

use ryo_language::walk::interface::SyntaxServicePort;

/// Bind vocabulary measurement and the node encoder at registration.
pub(crate) fn new<I, C, K>(
    instruments: I,
    cells: C,
    lookup: impl ryo_language::TreeLookup,
    fields: K,
    names: fn(&K) -> ryo_language::FieldNames,
) -> impl SyntaxServicePort + Clone + Send + Sync + 'static
where
    I: ryo_language::Instruments,
    K: Clone + Send + Sync + 'static,
    C: ryo_language::Cells + Clone + Send + Sync + 'static,
{
    super::service::SyntaxService::new(instruments, cells, lookup, move || names(&fields))
}
