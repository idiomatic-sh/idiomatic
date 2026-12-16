//! Bind the observer and readers before compiling expressions.
use super::interface::FlatEvalServicePort;
use super::service::FlatEvalService;
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort;

/// Borrow the scan's columns without allocating or copying their cell storage.
pub(crate) fn new<'a, I, C>(kit: &I, columns: &'a [Vec<C>]) -> impl FlatEvalServicePort<'a, C>
where
    I: Instruments,
    C: ColumnReadServicePort,
{
    FlatEvalService::new(kit, columns)
}
