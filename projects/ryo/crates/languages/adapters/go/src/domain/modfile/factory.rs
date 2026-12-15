//! Select the module manifest reader.
/// Bind the selected worker's recorder to the manifest grammar.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::ModfileServicePort + Send + Sync + 'static {
    super::service::ModfileService::new(instruments)
}
