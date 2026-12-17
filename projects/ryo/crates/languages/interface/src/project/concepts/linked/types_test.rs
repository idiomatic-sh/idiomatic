//! Unit tests for `LinkedProject` storage helpers and `Debug`.
use super::types::LinkedProject;
use crate::author::types::{EntryObservation, ObservedEntries};
use crate::author::types::{ManifestName, PrimaryFileRole, SourcePath};
use crate::connection::concepts::manifest::types::{
    ManifestReader, ProjectRequest, Resolved, Support,
};
use crate::connection::errors::ProjectError;
use crate::project::interface::{NoPerFileProject, ProjectUseCase};
use crate::project::interface::{PerFileHandle, ProjectEntrySource};
use crate::project::service as project;
use instrumentation::{Instruments, Off};
use ryo_relations::catalog::schema::{
    AnalyzedSource, FilePackage, ManifestDiagnostic, ModuleIdentity, PackageDependency,
    ProjectNamespaceMembership, SourceDependency, WorkspaceMember,
};
use ryo_relations::terms::types::AbsenceCause;

struct EmptyProjectUseCase;

impl ProjectUseCase for EmptyProjectUseCase {
    type Derived = ();
    type PerFile = NoPerFileProject;
    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        observed.as_slice()
    }

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Unsupported
    }
    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Absent
    }
    fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<()>, ProjectError> {
        Ok(Resolved::default())
    }
    fn package_dependency<Worker>(&self) -> Support<ManifestReader<PackageDependency, (), Worker>>
    where
        Worker: Instruments,
    {
        project::absent(AbsenceCause::NoManifests)
    }
    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, (), Worker>>
    where
        Worker: Instruments,
    {
        project::absent(AbsenceCause::NoManifests)
    }
    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, (), Worker>>
    where
        Worker: Instruments,
    {
        project::absent(AbsenceCause::NoManifests)
    }
    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, (), Worker>>
    where
        Worker: Instruments,
    {
        project::absent(AbsenceCause::NoManifests)
    }
    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, (), Worker>>
    where
        Worker: Instruments,
    {
        project::absent(AbsenceCause::NoManifests)
    }
    fn module_identity<Worker>(&self) -> Support<ManifestReader<ModuleIdentity, (), Worker>>
    where
        Worker: Instruments,
    {
        project::absent(AbsenceCause::NoManifests)
    }
    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, (), Worker>>
    where
        Worker: Instruments,
    {
        project::absent(AbsenceCause::NoManifests)
    }
    fn manifest_diagnostic<Worker>(&self) -> Support<ManifestReader<ManifestDiagnostic, (), Worker>>
    where
        Worker: Instruments,
    {
        project::absent(AbsenceCause::NoManifests)
    }
}

#[test]
fn linked_project_accessors_and_debug() {
    let linked = LinkedProject::new(EmptyProjectUseCase, Off);
    assert!(
        linked.project.manifests().is_empty(),
        "borrows ProjectUseCase"
    );
    assert_eq!(format!("{:?}", linked.dispatcher.instruments), "Off");
    assert!(
        format!("{linked:?}").contains("LinkedProject"),
        "Debug names LinkedProject"
    );
}
