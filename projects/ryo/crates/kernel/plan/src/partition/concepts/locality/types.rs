//! Result of the locality analysis.

use crate::partition::concepts::columns::types::Locality;
use ryo_operators::prepare::types::StepScope;

/// Per-step locality used for the cut and the corresponding worker scopes.
#[derive(Debug)]
pub struct OrdinaryScopes {
    /// Ordinary classification before any slicing.
    pub local: Vec<Locality>,
    /// Worker scope of each classified step, in ordinal order.
    pub scopes: Vec<StepScope>,
}
