//! Construct the worker's vocabulary service.

/// Use the selected kit to measure vocabulary assembly.
pub(crate) fn new(instruments: impl ryo_language::Instruments) -> impl super::SyntaxServicePort {
    super::service::SyntaxService::new(instruments)
}
