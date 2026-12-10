//! declared_readers: the compiler accepts this.

use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, Bytes, FileId, ManifestName, ManifestReader, Missing, ObservedEntries,
    PrimaryFileRole, ProjectEntries, ProjectError, ProjectRequest, Resolved, RowWriter, SourcePath,
    Support, Symbols, WorkspaceMember, absent, reads_manifests,
};

struct MemberEntry {
    workspace: FileId,
    package: FileId,
    include: bool,
}

fn should_include(entry: &MemberEntry) -> bool {
    entry.include
}

struct Members;

ryo_language::reads! {
    Members => WorkspaceMember, manifests(Vec<MemberEntry>) |input, _symbols|
    model entries: &[MemberEntry] = (Some(input.derived.as_slice())) {
        each (entries.iter()) as entry {
            given workspace = entry.workspace;
            require should_include(entry);
            when should_include(entry) {
                true => {
                    row {
                        workspace: value(workspace),
                        package: value(entry.package),
                    }
                }
                false => {}
            }
        }
        partial "partial workspace" => Missing::Any;
        partial_at FileId::from(1_u32), "partial file" => Missing::Any;
    }
}

macro_rules! all_but_workspace_member {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $( all_but_workspace_member!(@one $module $variant); )*
    };
    (@one workspace_member WorkspaceMember) => {};
    (@one $module:ident $variant:ident) => {
        fn $module(&self) -> Support<ManifestReader<ryo_language::$variant, Self::Derived>> {
            absent(AbsenceCause::NoManifests)
        }
    };
}

struct DeclaredProject;

impl ProjectUseCase for DeclaredProject {
    type Derived = Vec<MemberEntry>;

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

    fn workspace_member(&self) -> Support<ManifestReader<WorkspaceMember, Self::Derived>> {
        reads_manifests::<Members>()
    }

    ryo_language::each_relation!(all_but_workspace_member);
}

fn main() {
    let project = DeclaredProject;
    let _support = project.workspace_member();
}
