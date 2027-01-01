//! Construct the `rules load` entry service.

use super::entry::LoadEntryService;
use crate::public::rules::client::Client;
use instrumentation::Instruments;
use ryo_bindings::binding::interface::BindingServicePort;

/// Construct the public `rules` client around `binding` and `instruments`.
pub(crate) const fn new<B, I>(binding: B, instruments: I) -> impl Client
where
    B: BindingServicePort,
    I: Instruments,
{
    LoadEntryService::new(binding, instruments)
}
