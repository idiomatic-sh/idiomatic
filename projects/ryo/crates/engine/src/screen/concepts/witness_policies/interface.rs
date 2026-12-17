//! File-scoped loans of selected witness policies.

use crate::screen::concepts::fact_words::interface::FactWordsServicePort;
use crate::screen::concepts::probe::interface::ProbeServicePort;
/// File-scoped loans of selected witness policies.
pub(crate) trait WitnessPoliciesServicePort {
    type Guards: ProbeServicePort;
    type Words: FactWordsServicePort;
    fn guards(&self) -> &Self::Guards;
    fn words(&self) -> &Self::Words;
}
