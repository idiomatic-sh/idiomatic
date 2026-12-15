//! Construct the default selection policy with the caller's observer.
use super::interface::SelectServicePort;
use super::service::SelectService;
use instrumentation::Instruments;

/// Use the compiled projection and index facts to decide how to emit rows.
pub fn new(kit: impl Instruments) -> impl SelectServicePort {
    SelectService::new(kit)
}
