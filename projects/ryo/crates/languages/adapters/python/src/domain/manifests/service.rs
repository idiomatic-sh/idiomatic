//! The `manifests` service: the implementation of the concept's interface, with no IO and no ports.

use super::interface::Manifests;
use ryo_language::Relation;

/// All manifest-backed catalog relations implemented by Python.
const RELATIONS: &[Relation] = &[
    Relation::AnalyzedSource,
    Relation::FilePackage,
    Relation::ManifestDiagnostic,
    Relation::ModuleIdentity,
    Relation::PackageDependency,
    Relation::ProjectNamespaceMembership,
    Relation::SourceDependency,
    Relation::WorkspaceMember,
];

/// The `manifests` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ManifestsService;

impl Manifests for ManifestsService {
    fn relations(&self) -> &'static [Relation] {
        RELATIONS
    }
}
