//! Bind Go import-path extraction to the worker's name reader and instruments.
use super::interface::FactNotesServicePort;
use super::service::FactNotesService;
use crate::domain::literals::interface::LiteralTextServicePort;
use crate::domain::string_token::interface::StringTokenServicePort;
use ryo_language::Instruments;

/// Construct the per-worker import-note extractor.
pub(crate) fn new(
    names: impl StringTokenServicePort + Send + Sync + 'static,
    literals: impl LiteralTextServicePort + Send + Sync + 'static,
    instruments: impl Instruments,
) -> impl FactNotesServicePort {
    FactNotesService::new(names, literals, instruments)
}
