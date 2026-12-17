//! Dependency spec interpretation.
use crate::domain::packages::types::{Binding, Directory, Requirement, Spec};
use ryo_language::{DependencyKind, Optionality};
/// Interpret dependency specs relative to the declaring package.
pub(crate) trait RequirementsServicePort {
    /// Parses one manifest requirement entry.
    fn requirement(
        &self,
        base: Directory<'_>,
        binding: Binding<'_>,
        spec: Spec<'_>,
        kind: DependencyKind,
        optional: Optionality,
    ) -> Requirement;
}
