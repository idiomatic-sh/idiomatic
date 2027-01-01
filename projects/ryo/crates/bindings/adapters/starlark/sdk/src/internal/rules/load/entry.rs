//! `rules load` boundary translating public requests and delegating strictly to `BindingServicePort`.

use super::schemas;
use crate::public::rules::client::Client;
use crate::public::rules::errors::Error;
use crate::public::rules::types::Request;
use instrumentation::Instruments;
use ryo::query::Rule;
use ryo_bindings::binding::interface::BindingServicePort;

/// Boundary client translating public Starlark rule requests and delegating to `BindingServicePort`.
#[derive(Debug)]
pub(super) struct LoadEntryService<B, I> {
    /// Injected binding workflow evaluating Starlark packs.
    binding: B,
    /// Instrumentation recorder bound at the SDK edge.
    instruments: I,
}

impl<B, I> LoadEntryService<B, I>
where
    B: BindingServicePort,
    I: Instruments,
{
    /// Bind the underlying Starlark binding workflow and measurement instruments.
    pub(super) const fn new(binding: B, instruments: I) -> Self {
        Self {
            binding,
            instruments,
        }
    }
}

impl<B, I> Client for LoadEntryService<B, I>
where
    B: BindingServicePort,
    I: Instruments,
{
    fn load(&self, request: Request) -> Result<Vec<Rule>, Error> {
        self.instruments.measure(schemas::load_point(), || {
            let core_request = schemas::read(request)?;
            self.binding
                .load(core_request)
                .map(|loaded| loaded.0)
                .map_err(schemas::map_error)
        })
    }
}
