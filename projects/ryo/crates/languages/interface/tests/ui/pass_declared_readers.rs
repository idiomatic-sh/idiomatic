//! declared_readers: the compiler accepts this.
use core::marker::PhantomData;
use instrumentation::Off;
use ryo_relations::terms::collections::vocabularies;
use ryo_table::table::types::NameText;
use ryo_language::connection::concepts::manifest::interface::{ManifestReader, ManifestServicePort};
use ryo_language::author::types::{
    EntryObservation, ManifestName, ObservedEntries, PrimaryFileRole, SourcePath,
};
use ryo_language::connection::concepts::manifest::types::{ProjectRequest, Resolved, Support};
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::project_entry::interface::{
    ManifestModel, ProjectEntrySource,
};
use ryo_language::project::concepts::provider::interface::PerFileHandle;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::concepts::provider::types::NoPerFileReader;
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
    Members => WorkspaceMember, manifests(Vec<MemberEntry>) |input, symbols, _, worker|
    model entries: &[MemberEntry] = (ManifestModel::Present(input.derived.as_slice())) {
        each (entries.iter()) as entry {
            given label = worker.intern(symbols, NameText::from("workspace"));
            require label != ryo_relations::terms::types::Symbol::NO_SYMBOL;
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
        fn $module<Worker>(&self) -> Support<ManifestReader<ryo_relations::catalog::schema::$variant, Self::Derived, Worker>> where Worker: ManifestServicePort {
            Support::from(AbsenceCause::NoManifests)
        }
    };
}

struct DeclaredProject;

impl ProjectUseCase for DeclaredProject {
    type Derived = Vec<MemberEntry>;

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
        Ok(Resolved {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: Vec::new(),
            derived: Vec::new(),
        })
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(Members, _)>)
    }

    ryo_relations::each_relation!(all_but_workspace_member);
}

fn check<W: ManifestServicePort>(_: &W) {
    let project = DeclaredProject;
    let _support = project.workspace_member::<W>();
}

fn main() {
    let table = ryo_language::author::concepts::symbol_table::factory::new(
        ryo_relations::terms::factory::new(
            Off,
            vocabularies::declaration_kind::factory::new(Off),
            vocabularies::parameter_kind::factory::new(Off),
            vocabularies::value_kind::factory::new(Off),
            vocabularies::mapping_kind::factory::new(Off),
            vocabularies::dependency_kind::factory::new(Off),
            vocabularies::dependency_origin::factory::new(Off),
        ),
        Off,
    );
    check(&ryo_language::connection::concepts::manifest::factory::new(Off, table));
}
