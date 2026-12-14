//! Bind resolution to the provider's selected model readers.

use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_names::interface::ModelNames;

/// Retain the selected readers and recorder for the worker's lifetime.
pub(crate) const fn new<I, L, C, D, N>(
    lexical: L,
    declarations: C,
    definitions: D,
    names: N,
    instruments: I,
) -> super::service::ModelResolutionService<I, L, C, D, N>
where
    I: ryo_language::Instruments,
    L: ModelLexical,
    C: ModelDeclarationsServicePort,
    D: ModelDefinitionsServicePort,
    N: ModelNames,
{
    super::service::ModelResolutionService::new(
        lexical,
        declarations,
        definitions,
        names,
        instruments,
    )
}
