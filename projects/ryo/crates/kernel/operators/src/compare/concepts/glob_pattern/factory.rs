//! Bind the selected worker dependencies before compiling any patterns.
use super::interface::GlobPatternServicePort;
use super::service::GlobPatternService;
use instrumentation::Instruments;

/// Construct a compiler sharing the supplied recorder.
pub fn new(kit: impl Instruments) -> impl GlobPatternServicePort + Clone {
    GlobPatternService::new(kit)
}
