//! Open the scan chosen by the worker's composition root.
use super::interface::PrefixPassServicePort;
use crate::prefix::interface::PrefixSelectionServicePort;
use crate::run::types::NativeExtent;
use crate::steps::types::RelationInput;

/// Retain the resolver until the selected scan has finished using it.
pub fn new<W, F>(selection: W, resolve: F) -> impl PrefixPassServicePort
where
    W: PrefixSelectionServicePort,
    F: FnMut(RelationInput) -> NativeExtent,
{
    W::Pass::from((selection, resolve))
}
