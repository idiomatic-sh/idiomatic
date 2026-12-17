//! Validate a single grammar and freeze its vocabulary once per registration.
use super::interface::NumberedServicePort;
use super::schema::{CheckedVocabulary, ReaderParts};
use super::service::NumberedService;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use core::fmt::Debug;

use crate::connection::concepts::file_visit::interface::FileVisitServicePort;
use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::trees::interface::TreesServicePort;

/// Bind the worker factory to its grammar and the caller's visit policies.
pub fn new<I, W, D, S, T, E>(
    checked: CheckedVocabulary,
    workers: W,
    walk: W::Worker,
    readers: ReaderParts<D, S, T, E>,
    instruments: I,
    catalog: impl CatalogServicePort + Send + Sync + 'static,
    description: impl DescriptionServicePort + Send + Sync + 'static,
) -> impl NumberedServicePort<Worker = W::Worker> + Debug
where
    I: Instruments,
    T: TreesServicePort,
    E: FileVisitServicePort<I> + 'static,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    S: TokenWordsServicePort + Send + Sync + 'static,
{
    NumberedService::new(
        checked,
        workers,
        walk,
        readers,
        instruments,
        catalog,
        description,
    )
}
