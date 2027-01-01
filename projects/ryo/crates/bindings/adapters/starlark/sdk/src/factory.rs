//! Public composition root constructing the Starlark rule-loading SDK client.

use crate::internal::rules::load::composition as load_composition;
use crate::public::rules::client::Client;
#[cfg(feature = "instrumentation")]
use crate::public::rules::client::Recorder;
use instrumentation::{Instruments, Off};
use std::fmt::Debug;

/// Construct a Starlark rule-loading client wired to `instruments`.
fn build_with_instruments<I>(instruments: I) -> impl Client
where
    I: Instruments + Debug + Send + Sync + 'static,
{
    let binding = ryo_binding_starlark_runtime::factory::new(instruments.clone());
    load_composition::build(binding, instruments)
}

#[cfg(feature = "instrumentation")]
impl<I: Instruments + Debug + Send + Sync + 'static> Recorder for I {
    fn build_client(self) -> impl Client {
        build_with_instruments(self)
    }
}

/// Construct the canonical Starlark rule-loading client.
#[must_use = "use the client to load Starlark .star scripts into typed Ryo rules"]
pub fn new() -> impl Client {
    build_with_instruments(Off)
}
