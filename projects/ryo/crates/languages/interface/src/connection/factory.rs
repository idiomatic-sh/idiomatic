//! Bind the selected provider and its file for the lifetime of one visit.

use super::interface::{FactSource, Fillers};
use super::service::ProviderFactSource;
use instrumentation::Instruments;

/// Lend one worker's catalog operations over its own parsed model.
pub(crate) fn new<'a, 'f, W, I>(
    worker: &'a W,
    file: &'a mut W::File<'f>,
) -> impl FactSource<Instruments = I> + 'a
where
    W: Fillers<Instruments = I>,
    I: Instruments,
    'f: 'a,
{
    ProviderFactSource::new(worker, file)
}
