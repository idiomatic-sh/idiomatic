//! Bind provider-specific policies to the shared test and benchmark edge.
use ryo_language::Instruments;
use ryo_language::Symbol;
use ryo_language::TermsServicePort;
use ryo_language::UnknownReason;
use ryo_language::author::concepts::targets::interface::TargetsServicePort;
use ryo_language::author::concepts::{builders, element_reads, source_trees, symbol_table};
use ryo_language::project::types::TargetRoles;

use source_trees::interface::SourceTreesServicePort;
use symbol_table::interface::SymbolTableServicePort;

/// Share the supplied kit between interning and spelling.
pub(crate) fn table(kit: impl Instruments) -> impl SymbolTableServicePort + Clone + Send + Sync {
    symbol_table::factory::new(ryo_provider_fixtures::terms(kit.clone()), kit)
}

/// CSS produces its own token stream. The adapter uses the source policy for text access.
pub(crate) fn source(kit: impl Instruments) -> impl SourceTreesServicePort + Send + Sync {
    let builders = builders::factory::new(
        kit.clone(),
        element_reads::factory::new(kit.clone()),
        table(kit.clone()),
    );
    source_trees::factory::new(kit, builders, |_, _, _| {})
}

/// Pair the provider's resolver with the chosen encoding of unknown targets.
pub(crate) fn target_roles(
    kit: impl Instruments,
) -> TargetRoles<
    impl TargetsServicePort + Clone + Send + Sync,
    impl Fn(UnknownReason) -> Symbol + Clone + Send + Sync,
> {
    let terms = ryo_provider_fixtures::terms(kit.clone());
    TargetRoles {
        targets: ryo_language::author::concepts::targets::factory::new(kit),
        unknown_symbol: move |reason| TermsServicePort::unknown_symbol(&terms, reason),
    }
}
