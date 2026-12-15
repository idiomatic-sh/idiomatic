//! Bind the selected worker dependencies before compiling any patterns.

use super::interface::GlobMatchingServicePort;
use crate::compare::concepts::glob_pattern::interface::GlobPatternServicePort;
use instrumentation::Instruments;

/// Construct a compiler sharing the supplied recorder.
pub(crate) fn new(
    kit: &impl Instruments,
    patterns: impl GlobPatternServicePort,
) -> impl GlobMatchingServicePort {
    super::service::GlobMatchingService::new(kit, patterns)
}
