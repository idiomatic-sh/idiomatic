//! Parse compatible packs and retain request order.

use super::types::ParsedLoad;
use crate::load::types::LoadRequest;

/// Parse compatible packs and retain request order.
pub(crate) trait CatalogParseServicePort: Send + Sync {
    /// Group parsed programs by their compatible module catalog in request order.
    fn parse_packs(&self, request: &LoadRequest<'_>) -> ParsedLoad;
}
