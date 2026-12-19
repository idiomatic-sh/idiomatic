//! Compose the same reader, writer and name policy for author fixtures.
use instrumentation::{Instruments, Off};
use ryo_language::author::concepts::builders::interface::BuildersServicePort;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort;
use ryo_language::author::concepts::expansion_marks::interface::ExpansionMarksServicePort;
use ryo_language::author::concepts::names::interface::NamesServicePort;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::{
    builders, element_reads, expansion_marks, names, symbol_table,
};
/// Select closed terms for a file.
pub(crate) fn table() -> impl SymbolTableServicePort + Clone + Send + Sync {
    measured_table(Off)
}
/// Reuse the selected recorder for manifest spelling and vocabulary operations.
pub(crate) fn measured_table(
    kit: impl Instruments,
) -> impl SymbolTableServicePort + Clone + Send + Sync {
    symbol_table::factory::new(super::fixture_terms::new(kit.clone()), kit)
}
/// Read values from a syntax table.
pub(crate) fn reads() -> impl ElementReadsServicePort {
    element_reads::factory::new(Off)
}
/// Construct a syntax writer on a chosen worker.
pub(crate) fn writer(kit: impl Instruments) -> impl BuildersServicePort {
    builders::factory::new(kit, reads(), table())
}
/// Bind name staging to the test table.
pub(crate) fn names() -> impl NamesServicePort {
    names::factory::new(table(), Off)
}
/// Mark expansions on the test reader.
pub(crate) fn marks(kit: impl Instruments) -> impl ExpansionMarksServicePort {
    expansion_marks::factory::new(kit, reads())
}
