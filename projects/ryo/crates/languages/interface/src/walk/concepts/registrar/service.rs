//! Keep table and tree policies on the registration worker.
use super::interface::RegistrarServicePort;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use instrumentation::{Instruments, PointName};
use ryo_tree::trees::interface::TreesServicePort;

/// Registration choices shared by every worker in a language.
pub(super) struct RegistrarService<S, T, I> {
    /// Token spelling policy.
    tokens: S,
    /// Reader storage factory.
    trees: T,
    /// Recorder observing worker policy selection.
    instruments: I,
}
impl<S, T, I: Instruments> RegistrarService<S, T, I> {
    /// Retain the selected spelling and tree policies.
    pub(super) fn new(tokens: S, trees: T, instruments: I) -> Self {
        Self {
            tokens,
            trees,
            instruments,
        }
    }
}
impl<
    S: TokenWordsServicePort<Table: Send + Sync + 'static> + Clone + Send + Sync + 'static,
    T: TreesServicePort,
    I: Instruments,
> RegistrarServicePort for RegistrarService<S, T, I>
{
    type Trees = T;
    type Table = S;
    fn trees(&self) -> &T {
        &self.trees
    }
    fn symbol_table(&self) -> S {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RegistrarService.symbol_table)
            )),
            || self.tokens.clone(),
        )
    }
}
