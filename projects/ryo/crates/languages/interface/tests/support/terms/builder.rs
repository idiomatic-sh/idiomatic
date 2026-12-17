//! Supply the full closed vocabulary at the test boundary.
use instrumentation::Instruments;
use ryo_relations::terms::collections::vocabularies;
use ryo_relations::terms::interface::TermsServicePort;
/// Bind the test recorder to each vocabulary.
pub(crate) fn new(instruments: impl Instruments) -> impl TermsServicePort + Clone + Send + Sync {
    ryo_relations::terms::factory::new(
        instruments.clone(),
        vocabularies::declaration_kind::factory::new(instruments.clone()),
        vocabularies::parameter_kind::factory::new(instruments.clone()),
        vocabularies::value_kind::factory::new(instruments.clone()),
        vocabularies::mapping_kind::factory::new(instruments.clone()),
        vocabularies::dependency_kind::factory::new(instruments.clone()),
        vocabularies::dependency_origin::factory::new(instruments),
    )
}
