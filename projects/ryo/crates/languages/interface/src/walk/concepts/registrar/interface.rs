//! Per-language storage selected by the registrar.
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_tree::trees::interface::TreesServicePort;
/// Selects how to register each checked walk and its paired project engine.
pub trait RegistrarServicePort: Sized {
    /// Tree storage selected by the registration owner.
    type Trees: TreesServicePort;
    /// Selected file storage and read policy.
    fn trees(&self) -> &Self::Trees;
    /// Policy shared by the registered walk and its readers.
    type Table: TokenWordsServicePort<Table: Send + Sync + 'static> + Send + Sync + 'static;

    /// Select the symbol table for the next language.
    fn symbol_table(&self) -> Self::Table;
}
