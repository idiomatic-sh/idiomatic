//! Bind the compilation recorder.
use super::interface::PackCompileServicePort;
use super::service::PackCompileService;
use instrumentation::Instruments;

/// Construct a structural pack compiler.
pub fn new(instruments: impl Instruments) -> impl PackCompileServicePort {
    PackCompileService::new(instruments)
}
