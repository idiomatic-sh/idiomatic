//! Bind the literal decoder to this worker.
use super::interface::{DecodeStrings, Literals};

/// Decode a stream using the selected interpretation of Go strings.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    literals: impl Literals + Clone + Send + Sync + 'static,
) -> impl DecodeStrings + Clone + Send + Sync + 'static {
    super::service::StringDecoder::new(instruments, literals)
}
