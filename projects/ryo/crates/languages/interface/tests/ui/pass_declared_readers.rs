//! declared_readers: the compiler accepts this.
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_language::author::types::{
    EntryObservation, ManifestName, ObservedEntries, PrimaryFileRole, SourcePath,
};
use ryo_language::connection::concepts::manifest::types::{
    ManifestReader, ProjectRequest, Resolved, Support,
};
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::project::interface::{NoPerFileProject, PerFileHandle, ProjectEntrySource};
use ryo_language::project::service::absent;
use ryo_relations::catalog::schema::WorkspaceMember;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::AbsenceCause;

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
        fn $module<Worker>(&self) -> Support<ManifestReader<ryo_language::$variant, Self::Derived, Worker>> where Worker: instrumentation::Instruments {
            absent(AbsenceCause::NoManifests)
        }
    };
}

struct DeclaredProject;

impl ProjectUseCase for DeclaredProject {
    type Derived = Vec<MemberEntry>;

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

    fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved::default())
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: Instruments,
    {
        ryo_language::project::service::reads_manifests::<Members, _>()
    }

    ryo_relations::each_relation!(all_but_workspace_member);
}

fn main() {
    let project = DeclaredProject;
    let _support = project.workspace_member::<Off>();
}
