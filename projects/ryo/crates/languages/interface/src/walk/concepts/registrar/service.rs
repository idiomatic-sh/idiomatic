//! Keep table and tree policies on the registration worker.
use super::interface::RegistrarServicePort;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use instrumentation::{Instruments, PointName};
use ryo_tree::trees::interface::TreesServicePort;

pub(super) struct RegistrarService<S, T, I> {
    tokens: S,
    trees: T,
    instruments: I,
}
impl<S, T, I: Instruments> RegistrarService<S, T, I> {
    pub(super) fn new(tokens: S, trees: T, instruments: I) -> Self {
        Self {
            tokens,
            trees,
            instruments,
        }
    }
}
impl<S: TokenWordsServicePort + Clone + Send + Sync + 'static, T: TreesServicePort, I: Instruments>
    RegistrarServicePort for RegistrarService<S, T, I>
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
