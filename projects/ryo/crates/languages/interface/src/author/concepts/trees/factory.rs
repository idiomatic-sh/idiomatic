//! Bind gap tokenization and event writing to one worker.
use super::interface::TreesServicePort;
use super::service::TreesService;
use crate::author::concepts::builders::interface::BuildersServicePort;
use crate::author::concepts::element_reads::types::TableBuilder;
use instrumentation::Instruments;
use ryo_table::table::types::Offset;
/// The caller chooses how uncovered source spans become tokens.
pub fn new(
    instruments: impl Instruments,
    builders: impl BuildersServicePort,
    gap: impl FnMut(&mut TableBuilder<'_>, Offset, Offset),
) -> impl TreesServicePort {
    TreesService::new(instruments, builders, gap)
}
