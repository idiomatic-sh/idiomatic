//! Bind provider-specific policies to the shared test and benchmark edge.
use ryo_language::Instruments;
use ryo_language::author::concepts::builders::interface::BuildersServicePort;
use ryo_language::author::concepts::decoded;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort;
use ryo_language::author::concepts::expansion_marks;
use ryo_language::author::concepts::expansion_marks::interface::ExpansionMarksServicePort;
use ryo_language::author::concepts::keys;
use ryo_language::author::concepts::keys::interface::KeysServicePort;
use ryo_language::author::concepts::names;
use ryo_language::author::concepts::names::interface::NamesServicePort;
use ryo_language::author::concepts::shapes;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort;

use ryo_language::author::concepts::{builders, element_reads, symbol_table};
use ryo_language::project::types::ExpansionRoles;

use symbol_table::interface::SymbolTableServicePort;

/// Share the supplied kit between interning and spelling.
pub(crate) fn table(kit: impl Instruments) -> impl SymbolTableServicePort + Clone + Send + Sync {
    symbol_table::factory::new(ryo_provider_fixtures::terms(kit.clone()), kit)
}

/// Configure expansion and shape classification for one registered Rust worker.
pub(crate) fn roles(
    kit: impl Instruments,
) -> ExpansionRoles<
    impl ElementReadsServicePort + Clone + Send + Sync,
    impl DecodedServicePort + Clone + Send + Sync,
    impl SymbolTableServicePort + Clone + Send + Sync,
    impl NamesServicePort + Clone + Send + Sync,
    impl BuildersServicePort + Send + Sync,
    impl ExpansionMarksServicePort + Send + Sync,
    impl ShapesServicePort + Clone + Send + Sync,
    impl KeysServicePort + Clone + Send + Sync,
> {
    let reads = element_reads::factory::new(kit.clone());
    let keys = keys::factory::new(kit.clone());
    let symbols = table(kit.clone());
    ExpansionRoles {
        expansion_marks: expansion_marks::factory::new(kit.clone(), reads.clone()),
        names: names::factory::new(symbols.clone(), kit.clone()),
        builders: builders::factory::new(kit.clone(), reads.clone(), symbols.clone()),
        shapes: shapes::factory::new(kit.clone(), keys.clone()),
        index: keys,
        decoded: decoded::factory::new(kit),
        symbols,
        elements: reads,
    }
}
