//! Bind builtin inventory reporting to the selected recorder.
use super::interface::QualificationServicePort;
use super::service::QualificationService;
use super::types::Builtin;
use ryo_language::Instruments;

/// Retain the worker recorder across files.
pub(crate) fn new(
    builtins: &'static [Builtin],
    instruments: impl Instruments,
) -> impl QualificationServicePort + Send + Sync + 'static {
    QualificationService::new(builtins, instruments)
}
