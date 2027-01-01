//! Public Starlark rule-loading client, request types, and error vocabulary.

pub use client::Client;
#[cfg(feature = "instrumentation")]
pub use client::Recorder;
pub use errors::Error;
pub use types::{
    Entry, ErrorDetail, ModulePath, ParamKey, ParamNumber, ParamText, ParamValue, Request, Source,
};

pub(crate) mod client;
pub(crate) mod errors;
pub(crate) mod types;
