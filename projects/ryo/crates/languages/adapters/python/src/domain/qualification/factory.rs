//! Bind builtin inventory reporting to the selected recorder.

use super::interface::QualificationServicePort;

/// Retain the worker recorder across files.
pub(crate) fn new(
    builtins: &'static [super::types::Builtin],
    instruments: impl ryo_language::Instruments,
) -> impl QualificationServicePort + Send + Sync + 'static {
    super::service::QualificationService::new(builtins, instruments)
}
