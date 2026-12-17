//! File-scoped loans of selected witness policies.

use crate::screen::concepts::fact_words::interface::FactWordsServicePort;
use crate::screen::concepts::probe::interface::ProbeServicePort;
/// File-scoped loans of selected witness policies.
pub(crate) trait WitnessPoliciesServicePort {
    /// Pre-witness admission policy.
    type Guards: ProbeServicePort;
    /// Fact and pattern policy.
    type Words: FactWordsServicePort;
    /// Borrow the selected admission policy.
    fn guards(&self) -> &Self::Guards;
    /// Borrow the selected fact policy.
    fn words(&self) -> &Self::Words;
}
