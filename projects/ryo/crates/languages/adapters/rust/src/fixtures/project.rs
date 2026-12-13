//! The test support of the `project` cases.

use crate::domain::fact_notes::interface::FactNotes as _;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::links::interface::RowReaders;
use crate::domain::module_tree::types::{
    Body, Cleanliness, ModDeclaration, ModuleFacts, ModuleSegment, ModuleSpelling, WrittenPathRef,
};
use crate::domain::paths::types::Section;
use crate::domain::paths::{interface::SelectProject as _, service::PathsService};
use crate::fixtures::contract::{QuietKit, Reading, want_file, want_flag, want_name};
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::outbound::conditions::factory::cargo_platform;
use crate::outbound::conditions::interface::ConditionsOutboundPort;
use crate::outbound::job_scheduling::fixtures::fake::JobSchedulingFake;
use crate::outbound::manifest::factory::toml;
use crate::outbound::manifest::interface::ManifestOutboundPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::pattern_matching::factory::globset;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort;
use crate::outbound::repository::fixtures::fake::RepositoryFake;
use crate::outbound::repository::interface::RepositoryOutboundPort;
use ryo_language::ProjectContextService;
use ryo_language::RootPath;

/// What the contract wrote for one relation: its rows in full, and the causes for which it read the relation only in part.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Wrote {
    /// The relation.
    pub(crate) relation: ryo_language::Relation,
    /// Its rows and causes.
    pub(crate) reading: Reading,
}

/// In-memory project environment using `RepositoryFake` and `JobSchedulingFake`.
pub(crate) struct FakeProjectPorts<M, P, C, N, R> {
    /// Cargo manifest classification.
    manifest_roles: crate::CargoManifests<QuietKit>,
    /// Readers selected by the fixture.
    readers: R,
    /// Indexes retained repository files before linking.
    indexer: crate::CargoIndex<QuietKit>,
    /// Decides which project phases the request requires.
    selector: crate::CargoSelection<QuietKit>,
    /// Reads packages once per workspace discovery round.
    package_reader: crate::CargoReader<QuietKit>,
    /// Repository path semantics.
    paths: PathsService<QuietKit>,
    /// Cargo platform batches.
    platforms: crate::CargoPlatforms<QuietKit>,
    /// Project receipt construction.
    context: ProjectContextService,
    /// Serial project link merger.
    merger: crate::CargoLinker<QuietKit>,
    /// Manifest parser adapter.
    pub(crate) manifest: M,
    /// In-memory files served by `RepositoryFake`.
    pub(crate) files: Vec<(String, String)>,
    /// Pattern matcher adapter.
    pub(crate) matching: P,
    /// Synchronous job scheduler fake.
    pub(crate) scheduler: JobSchedulingFake,
    /// Platform condition evaluator.
    pub(crate) conditions: C,
    /// Per-file note codec.
    pub(crate) notes: N,
    /// Quiet measuring kit.
    pub(crate) instruments: QuietKit,
}

impl<M, P, C, N, R: RowReaders> ProjectPorts for FakeProjectPorts<M, P, C, N, R>
where
    M: ManifestOutboundPort,
    P: PatternMatchingOutboundPort,
    C: ConditionsOutboundPort,
    N: NotesOutboundPort,
{
    type Manifest = M;
    type Matching = P;
    type Scheduler = JobSchedulingFake;
    type Conditions = C;
    type Notes = N;
    type Indexer = crate::CargoIndex<QuietKit>;
    type Selector = crate::CargoSelection<QuietKit>;
    type PackageReader = crate::CargoReader<QuietKit>;
    type Merger = crate::CargoLinker<QuietKit>;
    type Kit = QuietKit;

    fn manifest(&self) -> &Self::Manifest {
        &self.manifest
    }

    fn open_repository(&self, _root: &RootPath) -> impl RepositoryOutboundPort {
        RepositoryFake {
            files: self.files.clone(),
        }
    }

    fn matching(&self) -> &Self::Matching {
        &self.matching
    }

    fn scheduler(&self) -> &Self::Scheduler {
        &self.scheduler
    }

    fn conditions(&self) -> &Self::Conditions {
        &self.conditions
    }

    fn notes(&self) -> &Self::Notes {
        &self.notes
    }

    fn selector(&self) -> &Self::Selector {
        &self.selector
    }

    type ManifestRoles = crate::CargoManifests<QuietKit>;
    fn manifest_roles(&self) -> &Self::ManifestRoles {
        &self.manifest_roles
    }
    type Paths = PathsService<QuietKit>;
    fn paths(&self) -> &Self::Paths {
        &self.paths
    }
    type Rows = R;
    fn readers(&self) -> &Self::Rows {
        &self.readers
    }

    type Platforms = crate::CargoPlatforms<QuietKit>;
    fn platforms(&self) -> &Self::Platforms {
        &self.platforms
    }
    type ProjectContext = ProjectContextService;
    fn context(&self) -> &Self::ProjectContext {
        &self.context
    }
    fn package_reader(&self) -> &Self::PackageReader {
        &self.package_reader
    }

    fn indexer(&self) -> &Self::Indexer {
        &self.indexer
    }

    fn merger(&self) -> &Self::Merger {
        &self.merger
    }

    fn instruments(&self) -> &Self::Kit {
        &self.instruments
    }
}

/// The files of a workspace of two members, `a` depending on `b`.
pub(crate) fn workspace() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Cargo.toml", "[workspace]\nmembers = [\"a\", \"b\"]\n"),
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nb = { path = \"../b\" }\n",
        ),
        ("b/Cargo.toml", "[package]\nname = \"b\"\n"),
    ]
}

/// The files of a workspace of two members, `a` depending on `b` by version, which the workspace patches to `b`'s directory.
pub(crate) fn patched() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"a\", \"b\"]\n[patch.crates-io]\nb = { path = \"b\" }\n",
        ),
        (
            "a/Cargo.toml",
            "[package]\nname = \"a\"\n[dependencies]\nb = \"0.1\"\n",
        ),
        ("b/Cargo.toml", "[package]\nname = \"b\"\n"),
    ]
}

/// The notes of `facts`, written as the parse writes them.
pub(crate) fn encode(facts: &ModuleFacts) -> ryo_language::Bytes {
    let mut out = ryo_language::Bytes::default();
    postcard(QuietKit).write(&FactNotesService::new(QuietKit).note_of(facts), &mut out);
    out
}

/// The package `a`, rooted at `a/src/lib.rs`, which declares `b` and `c`; `b` writes a path into `c`.
pub(crate) fn linked() -> (Vec<ryo_language::Bytes>, Vec<ryo_language::FilePath>) {
    let declared = |name: &str| ModDeclaration {
        gate: crate::domain::module_tree::types::TestGate::Always,
        reach: crate::domain::module_tree::types::Exposure::Dependents,
        around: Vec::new(),
        name: ModuleSegment(name.into()),
        body: Body::File,
        path: Section::Absent,
    };
    let notes = vec![
        ryo_language::Bytes::default(),
        ryo_language::Bytes::default(),
        encode(&ModuleFacts {
            clean: Cleanliness::Clean,
            declared: Vec::new(),
            written: vec![WrittenPathRef {
                segments: vec![
                    ModuleSegment("crate".into()),
                    ModuleSegment("c".into()),
                    ModuleSegment("thing".into()),
                ],
                enclosing: Vec::new(),
                start: ryo_language::Offset::from(4),
                end: ryo_language::Offset::from(20),
                text: ModuleSpelling("crate::c::thing".into()),
                bound: None,
                scope: None,
            }],
        }),
        encode(&ModuleFacts {
            clean: Cleanliness::Clean,
            ..ModuleFacts::default()
        }),
        encode(&ModuleFacts {
            clean: Cleanliness::Clean,
            declared: vec![declared("b"), declared("c")],
            written: Vec::new(),
        }),
        ryo_language::Bytes::default(),
    ];
    let files = [
        "Cargo.toml",
        "a/Cargo.toml",
        "a/src/b.rs",
        "a/src/c.rs",
        "a/src/lib.rs",
        "b/Cargo.toml",
    ]
    .map(|path| ryo_language::FilePath::from(path.to_owned()))
    .to_vec();
    (notes, files)
}

/// The manifest at `path` as the run supplies it, with `text`.
pub(crate) fn manifest(path: &str, text: &str) -> ryo_language::ManifestFile {
    ryo_language::ManifestFile {
        path: ryo_language::FilePath::from(path.to_owned()),
        text: ryo_language::ManifestText::from(text.to_owned()),
    }
}

/// The manifest at `path` of the files `held`, with the text it has there.
pub(crate) fn held_manifest(
    held: &[(&'static str, &'static str)],
    path: &str,
) -> ryo_language::ManifestFile {
    let text = held
        .iter()
        .find(|(each, _)| *each == path)
        .map_or("", |(_, text)| *text);
    manifest(path, text)
}

/// A relation that was read and has no row and no cause.
pub(crate) const fn nothing(relation: ryo_language::Relation) -> Wrote {
    Wrote {
        relation,
        reading: Reading {
            rows: &[],
            causes: &[],
        },
    }
}

/// `package_dependency` for the workspace of two members, `a` depending on `b`.
pub(crate) const A_DEPENDS_ON_B: Wrote = Wrote {
    relation: ryo_language::Relation::PackageDependency,
    reading: Reading {
        rows: &[&[
            want_file("a/Cargo.toml"),
            want_file("b/Cargo.toml"),
            want_name("b"),
            want_name("b"),
            want_name("normal"),
            want_name(""),
            want_flag(false),
            want_name("path"),
            want_name(""),
            want_flag(false),
            want_name(""),
            want_name(""),
            want_name(""),
            want_name(""),
            want_name(""),
            want_name(""),
        ]],
        causes: &[],
    },
};

/// `package_dependency` for the workspace of two members, `a` depending by version on `b`, which the workspace's `[patch]` puts in
/// its directory.
pub(crate) const A_DEPENDS_ON_PATCHED_B: Wrote = Wrote {
    relation: ryo_language::Relation::PackageDependency,
    reading: Reading {
        rows: &[&[
            want_file("a/Cargo.toml"),
            want_file("b/Cargo.toml"),
            want_name("b"),
            want_name("b"),
            want_name("normal"),
            want_name(""),
            want_flag(false),
            want_name("registry"),
            want_name("0.1"),
            want_flag(false),
            want_name(""),
            want_name(""),
            want_name(""),
            want_name(""),
            want_name(""),
            want_name("b"),
        ]],
        causes: &[],
    },
};

/// `workspace_member` for the workspace of two members.
pub(crate) const TWO_MEMBERS: Wrote = Wrote {
    relation: ryo_language::Relation::WorkspaceMember,
    reading: Reading {
        rows: &[
            &[want_file("Cargo.toml"), want_file("a/Cargo.toml")],
            &[want_file("Cargo.toml"), want_file("b/Cargo.toml")],
        ],
        causes: &[],
    },
};

/// `workspace_member` for the package `a` alone.
pub(crate) const A_ALONE: Wrote = Wrote {
    relation: ryo_language::Relation::WorkspaceMember,
    reading: Reading {
        rows: &[&[want_file("a/Cargo.toml"), want_file("a/Cargo.toml")]],
        causes: &[],
    },
};

/// Both manifest relations, read in part because the one manifest was refused.
pub(crate) const REFUSED: &[Wrote] = &[
    Wrote {
        relation: ryo_language::Relation::PackageDependency,
        reading: Reading {
            rows: &[],
            causes: &["`Cargo.toml` was refused: unclosed table, expected `]`"],
        },
    },
    Wrote {
        relation: ryo_language::Relation::WorkspaceMember,
        reading: Reading {
            rows: &[],
            causes: &["`Cargo.toml` was refused: unclosed table, expected `]`"],
        },
    },
];

/// Runs `body` with a borrowed `ProjectRequest<'_>` over disk for `manifests`, `notes`, `files`, and `relation`.
pub(crate) fn with_request<R>(
    manifests: &[ryo_language::ManifestFile],
    notes: &[ryo_language::Bytes],
    files: &[ryo_language::FilePath],
    relation: ryo_language::Relation,
    body: impl FnOnce(&ryo_language::ProjectRequest<'_>) -> R,
) -> R {
    let search_scope = ryo_language::ProjectSearchScope::default();
    let given_inventory = ryo_language::GivenProjectInventory::default();
    let observed_entries = ryo_language::ObservedEntries::default();
    let root = RootPath::from(".".to_owned());
    let note_slices: Vec<ryo_language::ByteSlice<'_>> =
        notes.iter().map(ryo_language::Bytes::as_slice).collect();
    let wanted = [relation];
    let request = ryo_language::ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: ryo_language::Repository::Disk,
        root: &root,
        manifests,
        notes: &note_slices,
        files,
        wanted: &wanted,
    };
    body(&request)
}

/// The contract over a repository holding these files, read by the real manifest and matching adapters.
pub(crate) fn use_case(
    held: Vec<(&'static str, &'static str)>,
) -> ProjectContract<
    impl ProjectPorts<Rows = FixtureReaders>,
    impl crate::domain::link_state::interface::LinkState,
> {
    ProjectContract::new(
        project_ports(held),
        crate::domain::link_state::service::LinkStateService::new(QuietKit),
    )
}

/// Register the real manifest plan with the readers selected for this fixture.
pub(crate) fn registered(
    held: Vec<(&'static str, &'static str)>,
) -> impl ryo_language::ProjectEngine {
    use crate::inbound::use_cases::project::use_case::RustManifests;
    let project = use_case(held);
    let readers = project.env.readers().clone();
    ryo_language::link!(@project project, QuietKit, RustManifests, readers)
}

/// Supply the same repository and selected domain workers to alternative numbering policies.
pub(crate) fn project_ports(
    held: Vec<(&'static str, &'static str)>,
) -> impl ProjectPorts<Rows = FixtureReaders> {
    project_ports_with_rows(held, crate::cargo_rows(QuietKit))
}

/// Select a custom set of row collaborators without changing project resolution.
pub(crate) fn project_ports_with_rows<R>(
    held: Vec<(&'static str, &'static str)>,
    rows: R,
) -> impl ProjectPorts<Rows = R>
where
    R: RowReaders,
{
    let mut files: Vec<(String, String)> = held
        .into_iter()
        .map(|(path, text)| (path.to_owned(), text.to_owned()))
        .collect();
    for source in ["a/src/lib.rs", "a/src/b.rs", "a/src/c.rs"] {
        files.push((source.to_owned(), String::new()));
    }
    FakeProjectPorts {
        manifest_roles: crate::cargo_manifests(QuietKit),
        readers: rows,
        indexer: crate::package_index(QuietKit),
        selector: crate::CargoSelection::new(QuietKit),
        paths: PathsService::new(QuietKit),
        platforms: crate::platform_batch(QuietKit),
        context: ProjectContextService,
        package_reader: crate::package_reader(QuietKit),
        merger: crate::link_merger(QuietKit),
        manifest: toml(QuietKit),
        files,
        matching: globset(QuietKit),
        scheduler: JobSchedulingFake,
        conditions: cargo_platform(QuietKit),
        notes: postcard(QuietKit),
        instruments: QuietKit,
    }
}

/// Repository supplied to a single project item reader.
#[derive(Clone, Copy)]
pub(crate) enum RepositoryCase {
    /// Two packages, with a source link between modules of package a.
    Linked,
    /// The linked repository without the declared child module b.
    MissingChild,
    /// A listed Cargo.toml with an unclosed table.
    Broken,
}

/// Prepend an unrelated file at the workspace root to shift every file ID. Both the complete
/// project and the one with a missing module must still yield the same paths and partial reports.
/// Require explicit expectations for both so dropping either scenario cannot yield a receipt.
pub(crate) fn check_links<Item>(
    subject: &Item,
    cases: &[crate::cases::Case<RepositoryCase, Wrote, ryo_language::ProjectError>],
) where
    Item: ryo_language::ManifestItem<FixtureReaders, Derived = crate::domain::links::types::Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
    super::contract::Collect:
        ryo_language::Rows<<Item::Relation as ryo_language::RelationsItem>::Row>,
{
    use crate::cases::{Expect, Word};
    let mut complete = false;
    let mut missing = false;
    for case in cases {
        let input = (case.input)();
        let Expect::Value(expected) = &case.expect else {
            continue;
        };
        assert_eq!(case.word, Word::Succeeds);
        let actual = read_inventory::<Item>(input, Inventory::WithUnrelatedFile)
            .expect("resolve the project for the link reader");
        assert_eq!(actual.relation, expected.relation, "{:?}", case.name);
        assert_eq!(
            actual.reading.causes, expected.reading.causes,
            "{:?}",
            case.name
        );
        // The extra file belongs to the root package whenever its manifest was accepted.
        let extra = [want_file("000.txt"), want_file("Cargo.toml")];
        let mut rows = expected.reading.rows.to_vec();
        if expected.relation == ryo_language::Relation::FilePackage
            && !matches!(input, RepositoryCase::Broken)
        {
            rows.insert(0, &extra);
        }
        assert_eq!(actual.reading.rows, rows, "{:?}", case.name);
        match input {
            RepositoryCase::Linked => {
                assert!(
                    !expected.reading.rows.is_empty(),
                    "the linked project must exercise the reader"
                );
                assert_eq!(actual.reading.causes.len(), 0);
                complete = true;
            }
            RepositoryCase::MissingChild => missing = true,
            RepositoryCase::Broken => {}
        }
    }
    assert!(
        complete && missing,
        "link readers require complete and missing-child cases"
    );
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check_links::<Item>), subject);
}

/// Resolve the repository, then call the selected item's own typed reader and decode every row.
pub(crate) fn read_item<Item>(case: RepositoryCase) -> Result<Wrote, ryo_language::ProjectError>
where
    Item: ryo_language::ManifestItem<FixtureReaders, Derived = crate::domain::links::types::Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
    super::contract::Collect:
        ryo_language::Rows<<Item::Relation as ryo_language::RelationsItem>::Row>,
{
    read_inventory::<Item>(case, Inventory::Original)
}

#[derive(Clone, Copy)]
pub(super) enum Inventory {
    Original,
    WithUnrelatedFile,
}

pub(super) fn read_inventory<Item>(
    case: RepositoryCase,
    inventory: Inventory,
) -> Result<Wrote, ryo_language::ProjectError>
where
    Item: ryo_language::ManifestItem<FixtureReaders, Derived = crate::domain::links::types::Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
    super::contract::Collect:
        ryo_language::Rows<<Item::Relation as ryo_language::RelationsItem>::Row>,
{
    let direct = read_route::<Item>(case, inventory, Route::Direct)?;
    let registered = read_route::<Item>(case, inventory, Route::Registered)?;
    assert_eq!(
        direct, registered,
        "registered projection must preserve every row and cause"
    );
    Ok(direct)
}

#[derive(Clone, Copy)]
enum Route {
    Direct,
    Registered,
}

fn read_route<Item>(
    case: RepositoryCase,
    inventory: Inventory,
    route: Route,
) -> Result<Wrote, ryo_language::ProjectError>
where
    Item: ryo_language::ManifestItem<FixtureReaders, Derived = crate::domain::links::types::Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
    super::contract::Collect:
        ryo_language::Rows<<Item::Relation as ryo_language::RelationsItem>::Row>,
{
    use ryo_language::RelationsItem as _;
    use ryo_language::project::interface::ProjectUseCase as _;
    let (held, mut notes, mut files) = match case {
        RepositoryCase::Linked | RepositoryCase::MissingChild => {
            let (mut notes, mut files) = linked();
            if matches!(case, RepositoryCase::MissingChild) {
                let child = files
                    .iter()
                    .position(|path| AsRef::<str>::as_ref(path) == "a/src/b.rs")
                    .expect("the linked repository includes module b");
                drop(files.remove(child));
                drop(notes.remove(child));
            }
            (workspace(), notes, files)
        }
        RepositoryCase::Broken => (
            vec![("Cargo.toml", "[package\nbroken")],
            vec![ryo_language::Bytes::default()],
            vec![ryo_language::FilePath::from("Cargo.toml".to_owned())],
        ),
    };
    if matches!(inventory, Inventory::WithUnrelatedFile) {
        files.insert(0, ryo_language::FilePath::from("000.txt".to_owned()));
        notes.insert(0, ryo_language::Bytes::default());
    }
    let manifests: Vec<_> = held
        .iter()
        .map(|(path, text)| manifest(path, text))
        .collect();
    let relation = Item::Relation::relation();
    with_request(&manifests, &notes, &files, relation, |request| {
        let mut symbols = ryo_language::Symbols::default();
        let mut out = super::contract::Collect::default();
        let unlisted = match route {
            Route::Direct => {
                let project = use_case(held);
                let resolved = project.resolve(request)?;
                (Item::READER.read)(
                    project.env.readers(),
                    &ryo_language::ManifestInput {
                        request,
                        derived: &resolved.derived,
                    },
                    &mut symbols,
                    &mut out,
                );
                resolved.unlisted
            }
            Route::Registered => {
                super::contract::read_project(&registered(held), request, &mut symbols, &mut out)?
                    .unlisted
            }
        };
        // The aggregate formatter deduplicates causes. Inspect raw reports before formatting.
        if matches!(case, RepositoryCase::Broken) {
            assert_eq!(out.partials_at, []);
            let expects_refusal = matches!(
                relation,
                ryo_language::Relation::FilePackage
                    | ryo_language::Relation::PackageDependency
                    | ryo_language::Relation::WorkspaceMember
            );
            assert_eq!(out.partials.len(), usize::from(expects_refusal));
            for (reported, _, missing) in &out.partials {
                assert_eq!(*reported, relation);
                assert_eq!(*missing, ryo_language::Missing::Any);
            }
        }
        let paths: Vec<_> = files
            .iter()
            .chain(&unlisted)
            .map(AsRef::<str>::as_ref)
            .collect();
        Ok(Wrote {
            relation,
            reading: super::contract::written(
                &out,
                &symbols,
                (&paths, &[b'x'; 32]),
                (ryo_language::SourcePath::from("a/src/b.rs"), relation),
                &[],
            ),
        })
    })
}

/// Retain the repository layout but deny resolution of relative paths and pending answers.
pub(crate) struct RestrictedPaths(pub(crate) PathsService<QuietKit>);

use crate::domain::paths::types::{
    Asked, Entry, EntryName, Height, Lying, Ownership, Relative, RepoPath, Settlement,
};
impl crate::domain::paths::interface::Paths for RestrictedPaths {
    type Selector<I: ryo_language::Instruments> = crate::domain::paths::types::ProjectSelector<I>;
    fn present<T>(&self, section: Section<T>) -> Option<T> {
        self.0.present(section)
    }

    fn directory_of(&self, path: &RepoPath) -> RepoPath {
        self.0.directory_of(path)
    }

    fn name_of(&self, path: &RepoPath) -> EntryName {
        self.0.name_of(path)
    }

    fn join(&self, _: &RepoPath, _: &Relative) -> Option<RepoPath> {
        None
    }

    fn written(&self, directory: &RepoPath, relative: &Relative) -> RepoPath {
        self.0.written(directory, relative)
    }

    fn manifest_in(&self, directory: &RepoPath) -> RepoPath {
        self.0.manifest_in(directory)
    }

    fn within(&self, path: &RepoPath, directory: &RepoPath) -> Lying {
        self.0.within(path, directory)
    }

    fn stem(&self, file: &RepoPath) -> EntryName {
        self.0.stem(file)
    }

    fn owns_directory(&self, file: &RepoPath) -> Ownership {
        self.0.owns_directory(file)
    }

    fn lexical_join(&self, _: &RepoPath, _: &Relative) -> Option<RepoPath> {
        None
    }

    fn found_above(&self, directory: &RepoPath, height: Height, name: &EntryName) -> RepoPath {
        self.0.found_above(directory, height, name)
    }

    fn told<K, V>(&self, asked: &mut Asked<K, V>, key: &K, pending: impl FnOnce() -> V) -> V
    where
        K: Ord + Clone,
        V: Clone,
    {
        self.0.told(asked, key, pending)
    }

    fn settlement_of<K, V>(&self, asked: &Asked<K, V>) -> Settlement
    where
        K: Ord,
    {
        self.0.settlement_of(asked)
    }

    fn entries_among(
        &self,
        files: &[ryo_language::FilePath],
        supplied: &[ryo_language::ManifestFile],
        directory: &RepoPath,
    ) -> Vec<Entry> {
        self.0.entries_among(files, supplied, directory)
    }

    fn fulfil<K, V>(&self, asked: &mut Asked<K, V>, _: impl FnMut(&K) -> V)
    where
        K: Ord,
    {
        asked.wanted.clear();
    }
}

/// A source that reports no dependencies for any manifest.
pub(crate) struct NoDeclarations;

impl crate::domain::dependencies::interface::ReadDeclarations for NoDeclarations {
    type Paths = ();
    type Conditions = ();
    fn new((): (), (): ()) -> Self {
        Self
    }
    fn declared_of(
        &self,
        _directory: &RepoPath,
        _manifest: &crate::domain::rust_targets::types::Manifest,
        _shared: crate::domain::dependencies::types::Shared<'_>,
        _platforms: &mut Asked<
            crate::domain::rust_targets::types::Platform,
            crate::domain::conditions::types::PlatformCondition,
        >,
    ) -> Vec<crate::domain::dependencies::types::DeclaredDependency> {
        Vec::new()
    }
}

/// The real manifest readers selected for these in-memory repositories.
type FixtureReaders = crate::CargoRows<QuietKit>;
