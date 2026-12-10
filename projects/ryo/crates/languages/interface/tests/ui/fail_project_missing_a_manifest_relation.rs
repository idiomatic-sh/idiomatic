//! project_missing_a_manifest_relation: the compiler rejects this.

use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, Bytes, FileId, ManifestName, ManifestReader, ObservedEntries, PrimaryFileRole,
    ProjectEntries, ProjectError, ProjectRequest, Resolved, RowWriter, SourcePath, Support,
    Symbols, absent,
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
        fn $module(
            &self,
        ) -> Support<ManifestReader<ryo_language::$variant, Self::Derived>> {
            absent(AbsenceCause::NoManifests)
        }
    };
}

struct Missing;

impl ProjectUseCase for Missing {
    type Derived = ();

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

    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project_entries(&self, _: &ProjectRequest, _: &mut ProjectEntries) {}

    fn resolve(&self, _: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved::default())
    }

    ryo_language::each_relation!(all_but_package_dependency);
}

fn main() {}
