//! Factory for the stateless direct-pull structural matcher.

use super::interface::MatcherServicePort;
use super::service::MatcherService;

/// Construct a stateless `MatcherServicePort`.
pub(crate) fn new() -> impl MatcherServicePort {
    MatcherService
}
