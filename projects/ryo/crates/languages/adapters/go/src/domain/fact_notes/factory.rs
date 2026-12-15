//! Bind Go import-path extraction to the worker's name reader and instruments.

use super::interface::FactNotesServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;

/// Construct the per-worker import-note extractor.
pub(crate) fn new(
    names: impl StringTokenServicePort + Send + Sync + 'static,
    literals: impl crate::domain::literals::interface::LiteralTextServicePort + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl FactNotesServicePort {
    super::service::FactNotesService::new(names, literals, instruments)
}
