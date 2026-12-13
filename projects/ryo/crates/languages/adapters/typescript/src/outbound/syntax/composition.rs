//! Select the Oxc implementation of each pass at the provider edge.

use crate::domain::fields::interface::Fields;
use ryo_language::Instruments;

/// Select Oxc passes and bind each to the provider kit.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn oxc_parser<I, F, N, D, T, E>(
    instruments: I,
    fields: F,
    roles: N,
    decoded: D,
    lazy: T,
    source: E,
) -> impl super::interface::SyntaxPort<I>
where
    I: Instruments,
    F: Fields + Send + Sync,
    N: crate::domain::numbered_fields::interface::NumberedFields + Send + Sync,
    D: ryo_language::Decoded + Send + Sync,
    T: ryo_language::Trees + Send + Sync,
    E: ryo_language::Trees + Send + Sync,
{
    use super::adapters::oxc_parser::{
        arena::service::ArenaService, flow::service::OxcFlowService,
        patterns::service::OxcPatternsService, projection::service::ProjectionService,
        semantics::service::SemanticsService, types::ParserPasses,
        writer::service::OxcWriterService,
    };
    // All deferred passes read from the same selected source reader.
    let lazy = std::sync::Arc::new(lazy);
    let arena = ArenaService::new(instruments.clone());
    let passes = ParserPasses {
        flow: OxcFlowService::new(
            instruments.clone(),
            std::sync::Arc::clone(&lazy),
            arena.clone(),
            SemanticsService::new(instruments.clone(), std::sync::Arc::clone(&lazy)),
        ),
        projection: ProjectionService::new(instruments.clone(), arena.clone()),
        writer: OxcWriterService::new(instruments.clone(), fields, roles, decoded, arena.clone()),
        semantics: SemanticsService::new(instruments.clone(), std::sync::Arc::clone(&lazy)),
        patterns: OxcPatternsService::new(instruments.clone(), lazy),
        arena,
    };
    super::factory::oxc_parser(instruments, source, passes)
}
