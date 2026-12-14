//! project_missing_a_manifest_relation: the compiler rejects this.

use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, ManifestName, ManifestReader, PrimaryFileRole,  ProjectError,
    ProjectRequest, Resolved, SourcePath, Support, absent,
};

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
        ) -> Support<ManifestReader<ryo_language::$variant, Self::Derived, Worker>> where Worker: ryo_language::Instruments {
            absent(AbsenceCause::NoManifests)
        }
    };
}

struct Missing;

impl ProjectUseCase for Missing {
    type Derived = ();

    type PerFile = ryo_language::NoPerFileProject;

    fn receipt<'a>(&'a self, observed: &'a ryo_language::ObservedEntries) -> &'a [ryo_language::EntryObservation] { observed.as_slice() }

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> { ryo_language::ProjectEntrySource::Absent }

    fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved::default())
    }

    ryo_language::each_relation!(all_but_package_dependency);
}

fn main() {}
