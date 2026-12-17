//! project_missing_a_manifest_relation: the compiler rejects this.
use ryo_language::author::types::{
    EntryObservation, ManifestName, ObservedEntries, PrimaryFileRole, SourcePath,
};
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::types::{ProjectRequest, Resolved, Support};
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
use ryo_language::project::concepts::provider::interface::PerFileHandle;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::concepts::provider::types::NoPerFileReader;
use ryo_relations::terms::types::AbsenceCause;

macro_rules! all_but_package_dependency {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $( all_but_package_dependency!(@one $module $variant); )*
    };
    (@one package_dependency PackageDependency) => {};
    (@one $module:ident $variant:ident) => {
        fn $module<Worker>(
            &self,
        ) -> Support<ManifestReader<ryo_relations::catalog::schema::$variant, Self::Derived, Worker>> where Worker: ryo_language::connection::concepts::manifest::interface::ManifestServicePort {
            Support::from(AbsenceCause::NoManifests)
        }
    };
}

struct Missing;

impl ProjectUseCase for Missing {
    type Derived = ();

    type PerFile = NoPerFileReader;

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        observed.as_ref()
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

    fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved::default())
    }

    ryo_relations::each_relation!(all_but_package_dependency);
}

fn main() {}
