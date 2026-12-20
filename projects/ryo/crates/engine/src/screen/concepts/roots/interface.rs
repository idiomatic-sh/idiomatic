//! Operations for roots during witness preparation.
use super::types::{AdmittedBinding, WordInternBindings};
use crate::screen::concepts::compile::types::{RootCertificates, WitnessProgram};
/// Caller-selected certificate policy for one screening scope.
pub trait RootsServicePort: Send + Sync {
    /// Collects bindings whose compiled witness roots, domain roots, or exact certificates evaluate
    /// pattern predicates (`TextMatching`/`SyntaxMatches`) requiring interned file position words.
    #[must_use = "Store collected word_intern_bindings on Screens to choose FindOnly vs Intern projection."]
    fn collect_word_intern_bindings(
        &self,
        program: &WitnessProgram,
        bindings: &[AdmittedBinding],
    ) -> WordInternBindings;
    /// Sort and deduplicate exact certificates, counting only the roots retained.
    fn finalize(&self, certificates: &mut RootCertificates);
}
