//! Unit tests for `LinkedService` storage helpers and `Debug`.
use super::interface::LinkedServicePort;
use super::types::RegisteredManifest;
use crate::author::types::{EntryObservation, ObservedEntries};
use crate::author::types::{ManifestName, PrimaryFileRole, SourcePath};
use crate::connection::concepts::manifest::types::{
    ManifestReader, ProjectRequest, Resolved, Support,
};
use crate::connection::errors::ProjectError;
use crate::project::concepts::project_entry::interface::ProjectEntrySource;
use crate::project::concepts::provider::interface::NoPerFileProject;
use crate::project::concepts::provider::interface::PerFileHandle;
use crate::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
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
        Support::from(AbsenceCause::NoManifests)
    }
    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, (), Worker>>
    where
        Worker: Instruments,
    {
        Support::from(AbsenceCause::NoManifests)
    }
    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, (), Worker>>
    where
        Worker: Instruments,
    {
        Support::from(AbsenceCause::NoManifests)
    }
    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, (), Worker>>
    where
        Worker: Instruments,
    {
        Support::from(AbsenceCause::NoManifests)
    }
    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, (), Worker>>
    where
        Worker: Instruments,
    {
        Support::from(AbsenceCause::NoManifests)
    }
    fn module_identity<Worker>(&self) -> Support<ManifestReader<ModuleIdentity, (), Worker>>
    where
        Worker: Instruments,
    {
        Support::from(AbsenceCause::NoManifests)
    }
    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, (), Worker>>
    where
        Worker: Instruments,
    {
        Support::from(AbsenceCause::NoManifests)
    }
    fn manifest_diagnostic<Worker>(&self) -> Support<ManifestReader<ManifestDiagnostic, (), Worker>>
    where
        Worker: Instruments,
    {
        Support::from(AbsenceCause::NoManifests)
    }
}

#[test]
fn linked_project_accessors_and_debug() {
    let linked = crate::link!(@compose EmptyProjectUseCase,Off,RegisteredManifest);
    assert!(linked.manifest_names().is_empty(), "borrows ProjectUseCase");
    assert_eq!(size_of_val(&linked), size_of::<Off>());
    assert!(
        format!("{linked:?}").contains("LinkedService"),
        "Debug names LinkedService"
    );
}
