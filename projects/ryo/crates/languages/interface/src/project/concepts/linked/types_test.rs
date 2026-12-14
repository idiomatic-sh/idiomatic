//! Unit tests for `LinkedProject` storage helpers and `Debug`.

use super::types::LinkedProject;
use crate::author::types::{ManifestName, PrimaryFileRole, SourcePath};
use crate::connection::concepts::manifest::types::{
    ManifestReader, ProjectRequest, Resolved, Support,
};
use crate::connection::errors::ProjectError;
use crate::project::interface::{NoPerFileProject, ProjectUseCase};
use crate::project::service::absent;
use instrumentation::Off;
use ryo_relations::terms::types::AbsenceCause;

struct EmptyProjectUseCase;

impl ProjectUseCase for EmptyProjectUseCase {
    type Derived = ();
    type PerFile = NoPerFileProject;
    fn receipt<'a>(
        &'a self,
        observed: &'a crate::ObservedEntries,
    ) -> &'a [crate::EntryObservation] {
        observed.as_slice()
    }

    fn per_file(&self) -> crate::PerFileHandle<'_, Self::PerFile> {
        crate::PerFileHandle::Unsupported
    }
    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn entry_source(&self) -> crate::ProjectEntrySource<'_, Self> {
        crate::ProjectEntrySource::Absent
    }
    fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<()>, ProjectError> {
        Ok(Resolved::default())
    }
    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_relations::package_dependency::PackageDependency, (), Worker>>
    where
        Worker: instrumentation::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }
    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_relations::workspace_member::WorkspaceMember, (), Worker>>
    where
        Worker: instrumentation::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }
    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_relations::source_dependency::SourceDependency, (), Worker>>
    where
        Worker: instrumentation::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }
    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_relations::analyzed_source::AnalyzedSource, (), Worker>>
    where
        Worker: instrumentation::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }
    fn file_package<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_relations::file_package::FilePackage, (), Worker>>
    where
        Worker: instrumentation::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }
    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_relations::module_identity::ModuleIdentity, (), Worker>>
    where
        Worker: instrumentation::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }
    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<
        ManifestReader<
            ryo_relations::project_namespace_membership::ProjectNamespaceMembership,
            (),
            Worker,
        >,
    >
    where
        Worker: instrumentation::Instruments,
    {
        absent(AbsenceCause::NoManifests)
    }
    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ryo_relations::manifest_diagnostic::ManifestDiagnostic, (), Worker>>
    where
        Worker: instrumentation::Instruments,
    {
        absent(AbsenceCause::NoManifests)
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
