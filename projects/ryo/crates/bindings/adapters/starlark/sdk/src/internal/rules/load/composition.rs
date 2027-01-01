//! Edge composition wiring a `BindingServicePort` into the public `rules::Client`.

use crate::public::rules::client::Client;
use instrumentation::Instruments;
use ryo_bindings::binding::interface::BindingServicePort;

/// Wire `binding` and `instruments` into the public `rules` client.
pub(crate) const fn build<B, I>(binding: B, instruments: I) -> impl Client
where
    B: BindingServicePort,
    I: Instruments,
{
    super::factory::new(binding, instruments)
}
