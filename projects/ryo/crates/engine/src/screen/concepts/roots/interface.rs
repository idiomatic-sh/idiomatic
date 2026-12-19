//! Operations for roots during witness preparation.
use super::types::AdmittedBinding;
use crate::screen::concepts::compile::types::RootCertificate;
use crate::screen::concepts::compile::types::WitnessProgram;
use rustc_hash::FxHashSet;
use ryo_plan::lower::types::BindingNumber;
/// Caller-selected certificate policy for one screening scope.
pub trait RootsServicePort: Send + Sync {
    /// Collects bindings whose compiled witness roots, domain roots, or exact certificates evaluate
    /// pattern predicates (`TextMatching`/`SyntaxMatches`) requiring interned file position words.
    #[must_use = "Store collected word_intern_bindings on Screens to choose FindOnly vs Intern projection."]
    fn collect_word_intern_bindings(
        &self,
        program: &WitnessProgram,
        bindings: &[AdmittedBinding],
    ) -> FxHashSet<BindingNumber>;
    /// Sort and deduplicate exact certificates, counting only the roots retained.
    fn finalize(&self, certificates: &mut Vec<RootCertificate>);
}
