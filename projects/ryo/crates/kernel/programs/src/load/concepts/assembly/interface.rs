//! Lower parsed packs and prepare the shared operator graph.

use crate::load::{
    concepts::catalog_parse::types::ParsedLoad,
    types::{LoadRequest, LoadedRules},
};

/// Lower parsed packs and prepare the shared operator graph.
pub(crate) trait AssemblyServicePort: Send + Sync {
    /// Lower parsed packs and construct a shared program, retaining every refusal.
    fn build(&self, request: &LoadRequest<'_>, parsed: ParsedLoad) -> LoadedRules;
}
