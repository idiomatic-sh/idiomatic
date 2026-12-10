//! Implementation of `Manifests`: TypeScript's six manifest-backed project relations.

use super::interface::Manifests;
use ryo_language::Relation;

/// All manifest-backed catalog relations implemented by TypeScript.
const RELATIONS: &[Relation] = &[
    Relation::AnalyzedSource,
    Relation::FilePackage,
    Relation::ManifestDiagnostic,
    Relation::PackageDependency,
    Relation::SourceDependency,
    Relation::WorkspaceMember,
];

/// Stateless service implementing `Manifests`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ManifestsService;

impl Manifests for ManifestsService {
    fn relations(&self) -> &'static [Relation] {
        RELATIONS
    }
}
