//! Open the scan chosen by the worker's composition root.
use super::interface::PrefixPassServicePort;
use crate::run::interface::RunServicePort;
use crate::run::types::NativeExtent;
use crate::steps::types::RelationInput;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Retain the resolver until the selected scan has finished using it.
pub fn new<'a, S, W, F>(owner: &'a mut W, resolve: F) -> impl PrefixPassServicePort + 'a
where
    W: RunServicePort<S>,
    S: WorkerTablesServicePort + 'a,
    F: FnMut(RelationInput) -> NativeExtent + 'a,
{
    W::Pass::from((owner, resolve))
}
