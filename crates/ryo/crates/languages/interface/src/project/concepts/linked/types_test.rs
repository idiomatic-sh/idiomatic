//! Unit tests for `LinkedProject` storage helpers and `Debug`.

use super::types::{LinkedProject, LinkedProjectState};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::manifest::types::{
    ManifestReader, ProjectRequest, Resolved, Support,
};
use crate::connection::errors::ProjectError;
use crate::project::interface::ProjectUseCase;
use crate::project::service::absent;
use instrumentation::Off;
use ryo_relations::{AbsenceCause, FileId, RowWriter};

struct EmptyProjectUseCase;

impl ProjectUseCase for EmptyProjectUseCase {
    type Derived = ();
    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project_entries(&self, _: &ProjectRequest, _: &mut ProjectEntries) {}
    fn file_entries(&self, _: &ProjectRequest, _: FileId, _: &Bytes, _: &mut ProjectEntries) {}
    fn file_rows(
        &self,
        _: &ProjectRequest,
        _: FileId,
        _: &Bytes,
        _: &ObservedEntries,
        _: &mut Symbols,
        _: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }
    fn resolve(&self, _: &ProjectRequest) -> Result<Resolved<()>, ProjectError> {
        Ok(Resolved::default())
    }
    fn package_dependency(
        &self,
    ) -> Support<ManifestReader<ryo_relations::package_dependency::PackageDependency, ()>> {
        absent(AbsenceCause::NoManifests)
    }
    fn workspace_member(
        &self,
    ) -> Support<ManifestReader<ryo_relations::workspace_member::WorkspaceMember, ()>> {
        absent(AbsenceCause::NoManifests)
    }
    fn source_dependency(
        &self,
    ) -> Support<ManifestReader<ryo_relations::source_dependency::SourceDependency, ()>> {
        absent(AbsenceCause::NoManifests)
    }
    fn analyzed_source(
        &self,
    ) -> Support<ManifestReader<ryo_relations::analyzed_source::AnalyzedSource, ()>> {
        absent(AbsenceCause::NoManifests)
    }
    fn file_package(
        &self,
    ) -> Support<ManifestReader<ryo_relations::file_package::FilePackage, ()>> {
        absent(AbsenceCause::NoManifests)
    }
    fn module_identity(
        &self,
    ) -> Support<ManifestReader<ryo_relations::module_identity::ModuleIdentity, ()>> {
        absent(AbsenceCause::NoManifests)
    }
    fn project_namespace_membership(
        &self,
    ) -> Support<
        ManifestReader<ryo_relations::project_namespace_membership::ProjectNamespaceMembership, ()>,
    > {
        absent(AbsenceCause::NoManifests)
    }
    fn manifest_diagnostic(
        &self,
    ) -> Support<ManifestReader<ryo_relations::manifest_diagnostic::ManifestDiagnostic, ()>> {
        absent(AbsenceCause::NoManifests)
    }
}

#[test]
fn linked_project_accessors_and_debug() {
    let linked = LinkedProject::new(EmptyProjectUseCase, Off);
    let state: &LinkedProjectState<EmptyProjectUseCase, Off> = linked.as_ref();
    assert!(
        state.project.manifests().is_empty(),
        "borrows ProjectUseCase"
    );
    assert_eq!(format!("{:?}", state.instruments), "Off");
    assert!(
        format!("{linked:?}").contains("LinkedProject"),
        "Debug names LinkedProject"
    );
}
