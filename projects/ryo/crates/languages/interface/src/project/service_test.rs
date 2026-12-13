//! Unit tests for `absent`, `Support::from_item`, and the `reads!` macro.

use crate::Support;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    GivenProjectInventory, ObservedEntries, ProjectSearchScope, Repository, RootPath,
};
use crate::connection::concepts::manifest::types::{ManifestInput, ProjectRequest, SupportAnswer};
use ryo_relations::workspace_member::{WorkspaceMember, WorkspaceMemberRow};
use ryo_relations::{AbsenceCause, FileId, Missing, ReportText, Rows};

struct FilteredMembers;

struct MemberEntry {
    workspace: FileId,
    package: FileId,
    include: bool,
}

crate::reads! {
    FilteredMembers => WorkspaceMember, manifests(Vec<MemberEntry>) |input, _symbols|
    model entries: &[MemberEntry] = (Some(input.derived.as_slice())) {
        each (entries.iter()) as entry {
            require entry.include;
            row {
                workspace: value(entry.workspace),
                package: value(entry.package),
            }
        }
        partial "partial scan" => Missing::Any;
    }
}

#[derive(Default)]
struct KeptMembers {
    rows: Vec<WorkspaceMemberRow>,
    partials: Vec<(String, Missing)>,
}

impl Rows<WorkspaceMemberRow> for KeptMembers {
    fn write(&mut self, row: WorkspaceMemberRow) {
        self.rows.push(row);
    }
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.partials
            .push((<&str>::from(report).to_owned(), missing));
    }
    fn partial_at(&mut self, _file: FileId, report: ReportText<'_>, missing: Missing) {
        self.partials
            .push((<&str>::from(report).to_owned(), missing));
    }
}

#[test]
fn reads_macro_filters_rows_and_emits_partials() {
    let support = Support::from_item::<FilteredMembers>();
    let SupportAnswer::Reads(reader) = support.as_ref() else {
        panic!("Support::from_item must produce Reads");
    };
    let root = RootPath::from("/repo".to_owned());
    let search_scope = ProjectSearchScope::Undeclared;
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let request = ProjectRequest {
        root: &root,
        repository: Repository::Given,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    };
    let derived = vec![
        MemberEntry {
            workspace: FileId::from(1_u32),
            package: FileId::from(2_u32),
            include: false,
        },
        MemberEntry {
            workspace: FileId::from(1_u32),
            package: FileId::from(3_u32),
            include: true,
        },
    ];
    let input = ManifestInput {
        request: &request,
        derived: &derived,
    };
    let mut symbols = Symbols::default();
    let mut kept = KeptMembers::default();
    (reader.read)(&instrumentation::Off, &input, &mut symbols, &mut kept);

    assert_eq!(
        kept.rows,
        vec![WorkspaceMemberRow {
            workspace: FileId::from(1_u32),
            package: FileId::from(3_u32),
        }],
        "require skips excluded entries and emits matching row"
    );
    assert_eq!(
        kept.partials,
        vec![("partial scan".to_owned(), Missing::Any)],
        "partial statement records cause and missing scope"
    );
}

#[test]
fn absent_preserves_cause() {
    let support = Support::<()>::absent(AbsenceCause::NoManifests);
    assert_eq!(
        support.as_ref(),
        &SupportAnswer::NotInThisLanguage(AbsenceCause::NoManifests),
        "absent wraps the supplied AbsenceCause"
    );
}

struct SymbolModelItem;

impl SymbolModelItem {
    const fn read() -> usize {
        1_usize
    }

    const fn rows() -> usize {
        2_usize
    }
}

struct InternedModel {
    workspace: FileId,
    package: FileId,
    interned: ryo_relations::Symbol,
}

fn build_model_with_symbols(
    input: &ManifestInput<'_, (FileId, FileId)>,
    symbols: &mut Symbols,
) -> InternedModel {
    use crate::author::concepts::symbol_table::interface::SymbolTable as _;
    use crate::author::concepts::symbol_table::service::SymbolTableService;
    use crate::author::types::ByteSlice;
    let interned = SymbolTableService.intern_derived(
        symbols,
        ByteSlice::default(),
        ryo_table::NameText::from("model-symbol"),
    );
    InternedModel {
        workspace: input.derived.0,
        package: input.derived.1,
        interned,
    }
}

crate::reads! {
    SymbolModelItem => WorkspaceMember, manifests((FileId, FileId)) |input, symbols|
    model built: InternedModel = (Some(build_model_with_symbols(input, symbols))) {
        require built.interned != ryo_relations::NO_SYMBOL;
        row {
            workspace: value(built.workspace),
            package: value(built.package),
        }
    }
}

#[test]
fn reads_macro_binds_symbols_in_model_expr_and_avoids_method_name_clash() {
    assert_eq!(SymbolModelItem::read(), 1_usize, "user read does not clash");
    assert_eq!(SymbolModelItem::rows(), 2_usize, "user rows does not clash");

    let support = Support::from_item::<SymbolModelItem>();
    let SupportAnswer::Reads(reader) = support.as_ref() else {
        panic!("Support::from_item must produce Reads");
    };
    let root = RootPath::from("/repo".to_owned());
    let search_scope = ProjectSearchScope::Undeclared;
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let request = ProjectRequest {
        root: &root,
        repository: Repository::Given,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    };
    let derived = (FileId::from(4_u32), FileId::from(9_u32));
    let input = ManifestInput {
        request: &request,
        derived: &derived,
    };
    let mut symbols = Symbols::default();
    let mut kept = KeptMembers::default();
    (reader.read)(&instrumentation::Off, &input, &mut symbols, &mut kept);
    assert_eq!(
        kept.rows,
        vec![WorkspaceMemberRow {
            workspace: FileId::from(4_u32),
            package: FileId::from(9_u32),
        }],
        "model expression referencing symbols emits expected row"
    );
}

#[test]
fn project_entries_preserve_prior_paths_and_count_only_provider_writes() {
    use crate::{FilePath, ProjectEntries, ProjectEntryCollector as _, ProjectEntryService};
    let kit = instrumentation::recording::Recorder::default();
    let empty = ProjectEntryService::new(MemberProject::Empty, kit.clone());
    let prior = FilePath::from("prior".to_owned());
    let files = [FilePath::from("new".to_owned())];
    let request = ProjectRequest {
        root: &RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: &ProjectSearchScope::Undeclared,
        given_inventory: &GivenProjectInventory::default(),
        observed_entries: &ObservedEntries::default(),
        manifests: &[],
        files: &files,
        notes: &[],
        wanted: &[],
    };
    let mut entries = ProjectEntries(vec![prior.clone()]);
    empty.collect(&request, &mut entries);
    assert_eq!(entries.0.as_slice(), std::slice::from_ref(&prior));
    let collector = ProjectEntryService::new(MemberProject::Extra(prior.clone()), kit.clone());
    collector.collect(&request, &mut entries);
    assert_eq!(entries.0, [prior.clone(), files[0].clone(), prior]);
    let snapshot = kit.snapshot().expect("entry writer closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["language.project.append"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.counts["entries"], 2);
}

trait Members: Send + Sync + 'static {
    fn target(&self, workspace: FileId) -> FileId;
}

struct RelativeMembers(std::sync::atomic::AtomicU32);

impl Members for RelativeMembers {
    fn target(&self, workspace: FileId) -> FileId {
        FileId::from(
            u32::from(workspace) + self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        )
    }
}

struct BoundMembers<R>(core::marker::PhantomData<fn() -> R>);

crate::reads! {
    BoundMembers<R: Members> => WorkspaceMember, manifests(FileId) |input, _symbols, readers|
    model workspace: FileId = (Some(*input.derived)) {
        row {
            workspace: value(*workspace),
            package: value(readers.target(*workspace)),
        }
    }
}

enum MemberProject {
    Empty,
    Extra(crate::FilePath),
}

macro_rules! member_support {
    (workspace_member) => {
        Support::from_item::<BoundMembers<RelativeMembers>>()
    };
    ($other:ident) => {
        Support::absent(AbsenceCause::NoManifests)
    };
}

macro_rules! member_readers {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $(fn $module<Kit>(&self) -> crate::Support<crate::ManifestReader<crate::$variant, Self::Derived, Self::Worker<Kit>>> where Kit: instrumentation::Instruments {
            member_support!($module)
        })*
    };
}

impl crate::project::interface::ProjectUseCase for MemberProject {
    type Worker<Kit: instrumentation::Instruments> = RelativeMembers;
    type Derived = FileId;
    type PerFile = crate::NoPerFileProject;

    fn per_file(&self) -> crate::PerFileHandle<'_, Self::PerFile> {
        crate::PerFileHandle::Unsupported
    }
    fn manifests(&self) -> &'static [crate::ManifestName] {
        &[]
    }
    fn primary_role(&self, _: crate::SourcePath<'_>) -> crate::PrimaryFileRole {
        crate::PrimaryFileRole::Source
    }
    fn entry_source(&self) -> crate::ProjectEntrySource<'_, Self> {
        match self {
            Self::Empty => crate::ProjectEntrySource::Absent,
            Self::Extra(_) => {
                crate::ProjectEntrySource::Provider(self, |project, request, entries| {
                    if let Self::Extra(path) = project {
                        entries.0.extend_from_slice(request.files);
                        entries.0.push(path.clone());
                    }
                })
            }
        }
    }
    fn resolve(
        &self,
        _: &ProjectRequest<'_>,
    ) -> Result<crate::Resolved<FileId>, crate::ProjectError> {
        Ok(crate::Resolved {
            derived: FileId::from(2_u32),
            refused: vec![],
            unlisted: vec![],
            consulted: vec![],
            observed_entries: vec![],
        })
    }
    ryo_relations::each_relation!(member_readers);
}

#[test]
fn generic_manifest_item_borrows_the_readers_bound_for_this_project() {
    use crate::ProjectEngine as _;
    let link = |offset: u32| {
        crate::link!(@project MemberProject::Empty,
            instrumentation::Off, crate::RegisteredManifest,
            RelativeMembers(offset.into()))
    };
    let first = link(3);
    let second = link(7);
    let request = ProjectRequest {
        root: &RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: &ProjectSearchScope::Undeclared,
        given_inventory: &GivenProjectInventory::default(),
        observed_entries: &ObservedEntries::default(),
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[ryo_relations::Relation::WorkspaceMember],
    };
    let mut actual = crate::ProjectFileRows::default();
    let mut expected = crate::ProjectFileRows::default();
    for (engine, package) in [(&first, 5_u32), (&second, 9), (&first, 6)] {
        let _resolved = engine
            .project(&request, &mut Symbols::default(), &mut actual)
            .expect("bound project reads members");
        expected.write(WorkspaceMemberRow {
            workspace: FileId::from(2_u32),
            package: FileId::from(package),
        });
    }
    assert_eq!(actual, expected);
}
