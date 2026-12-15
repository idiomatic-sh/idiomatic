//! Construct the worker's vocabulary service.
use super::service::SyntaxService;
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{Cells, FieldNames, Instruments, TreeLookup};

/// Bind vocabulary measurement and the node encoder at registration.
pub(crate) fn new<I, C, K>(
    instruments: I,
    cells: C,
    lookup: impl TreeLookup,
    fields: K,
    names: fn(&K) -> FieldNames,
) -> impl SyntaxServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    K: Clone + Send + Sync + 'static,
    C: Cells + Clone + Send + Sync + 'static,
{
    SyntaxService::new(instruments, cells, lookup, move || names(&fields))
}
