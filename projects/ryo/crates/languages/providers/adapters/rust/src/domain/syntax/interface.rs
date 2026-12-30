//! Contract for publishing the Rust syntax vocabulary and static grammar closures.

use ryo_language::Instruments;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;

/// Publishes the Rust walk vocabulary for a worker.
pub(crate) trait SyntaxServicePort: Send + Sync + 'static {
    /// Measuring kit bound to this vocabulary service.
    type Instruments: Instruments;

    /// Publish the complete Rust walk vocabulary: kinds, fields, roots, fixed names, and closures.
    fn vocabulary(&self) -> WalkVocabulary;
}
