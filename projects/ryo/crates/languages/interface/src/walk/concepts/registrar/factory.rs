//! Bind a symbol table policy and tree factory before registering a language.
use super::interface::RegistrarServicePort;
use super::service::RegistrarService;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use instrumentation::Instruments;
use ryo_tree::trees::interface::TreesServicePort;

/// Share the registrar's selected worker policies between languages.
pub fn new<S, T>(
    tokens: S,
    trees: T,
    instruments: impl Instruments,
) -> impl RegistrarServicePort<Table = S, Trees = T>
where
    S: TokenWordsServicePort<Table: Send + Sync + 'static> + Clone + Send + Sync + 'static,
    T: TreesServicePort,
{
    RegistrarService::new(tokens, trees, instruments)
}
