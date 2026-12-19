//! Bind the selected worker dependencies before compiling any patterns.
use super::interface::GlobMatchingServicePort;
use super::service::GlobMatchingService;
use crate::compare::concepts::glob_pattern::interface::GlobPatternServicePort;
use instrumentation::Instruments;

/// Construct a compiler sharing the supplied recorder.
pub fn new(
    kit: impl Instruments,
    patterns: impl GlobPatternServicePort + Clone,
) -> impl GlobMatchingServicePort + Clone {
    GlobMatchingService::new(kit, patterns)
}
