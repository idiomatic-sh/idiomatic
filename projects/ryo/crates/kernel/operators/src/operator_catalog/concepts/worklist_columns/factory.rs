//! Install worklist field resolution on the caller's paired readers.
use super::interface::WorklistColumnsServicePort;
use super::service::WorklistColumnsService;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;

/// Bind the paired reader session without touching root or edge fields.
pub(crate) fn new<'scan, C>(columns: C) -> impl WorklistColumnsServicePort<'scan, Pair = C> + 'scan
where
    C: ColumnsServicePort<'scan, 0> + 'scan,
{
    WorklistColumnsService::new(columns.recorder(), columns)
}
