//! Bind the selected worker dependencies before compiling any patterns.
use super::interface::GlobPatternServicePort;
use super::service::GlobPatternService;
use instrumentation::Instruments;

/// Construct a compiler sharing the supplied recorder.
pub(crate) fn new(kit: &impl Instruments) -> impl GlobPatternServicePort {
    GlobPatternService::new(kit)
}
