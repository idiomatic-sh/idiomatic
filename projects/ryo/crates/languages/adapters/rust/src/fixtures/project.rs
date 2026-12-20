//! The test support of the `project` cases.
use super::contract::Collect;
use crate::domain::conditions::types::PlatformCondition;
use crate::domain::dependencies::interface::ReadDeclarationsServicePort as ReadDeclarations;
use crate::domain::dependencies::types::{DeclaredDependencies, Shared};
use crate::domain::fact_notes;
use crate::domain::fact_notes::interface::FactNotesServicePort as _;
use crate::domain::link_state;
use crate::domain::link_state::interface::LinkStateServicePort as LinkState;
use crate::domain::links::types::Linked;
use crate::domain::module_tree::types::{
    Body, Cleanliness, Exposure, ModDeclaration, ModuleFacts, ModuleSegment, ModuleSpelling,
    TestGate, WrittenPathRef,
};
use crate::domain::paths::interface::PathsServicePort as Paths;
use crate::domain::paths::types::{
    Asked, DirectoryEntries, EntryName, Height, JoinedPath, KnownAnswer, Lying, ManifestSupply,
    Ownership, PathLinking, PendingKeys, Relative, RepoPath, Section, SectionPresence, Settlement,
};
use crate::domain::rust_targets::types::{Manifest, Platform};
use crate::fixtures::contract;
use crate::fixtures::contract::{QuietKit, Reading};
use crate::inbound::use_cases::project;
use crate::outbound::conditions::adapters::cargo_platform;
use crate::outbound::job_scheduling::fixtures::fake::JobSchedulingFake;
use crate::outbound::manifest::adapters::toml;
use crate::outbound::notes::adapters::postcard;
use crate::outbound::notes::interface::NotesOutboundPort as _;
use crate::outbound::pattern_matching::adapters::globset;
use crate::outbound::repository::fixtures::fake::RepositoryFake;
use crate::types::RustManifests;
use crate::types::{RustProjectAdapters, RustProjectInputs};
use ryo_language::CatalogMembership;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestInput;
use ryo_language::connection::concepts::manifest::types::ManifestSink;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest_item::interface::ManifestItemServicePort as ManifestItem;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;

/// What the contract wrote for one relation: its rows in full, and the causes for which it read the relation only in part.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Wrote {
    /// The relation.
    pub(crate) relation: Relation,
    /// Its rows and causes.
    pub(crate) reading: Reading,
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
pub(crate) fn encode(facts: &ModuleFacts) -> Bytes {
    let mut out = Bytes::default();
    postcard::factory::new(QuietKit)
        .write(&fact_notes::factory::new(QuietKit).note_of(facts), &mut out);
    out
}

/// The package `a`, rooted at `a/src/lib.rs`, which declares `b` and `c`; `b` writes a path into `c`.
pub(crate) fn linked() -> (Vec<Bytes>, Vec<FilePath>) {
    let declared = |name: &str| ModDeclaration {
        gate: TestGate::Always,
        reach: Exposure::Dependents,
        around: Vec::new(),
        name: ModuleSegment(name.into()),
        body: Body::File,
        path: Section::Absent,
    };
    let notes = vec![
        Bytes::default(),
        Bytes::default(),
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
        Bytes::default(),
    ];
    let files = [
        "Cargo.toml",
        "a/Cargo.toml",
        "a/src/b.rs",
        "a/src/c.rs",
        "a/src/lib.rs",
        "b/Cargo.toml",
    ]
    .map(|path| FilePath::from(path.to_owned()))
    .to_vec();
    (notes, files)
}

/// The manifest at `path` as the run supplies it, with `text`.
pub(crate) fn manifest(path: &str, text: &str) -> ManifestFile {
    ManifestFile {
        path: FilePath::from(path.to_owned()),
        text: ManifestText::from(text.to_owned()),
    }
}

/// The manifest at `path` of the files `held`, with the text it has there.
pub(crate) fn held_manifest(held: &[(&'static str, &'static str)], path: &str) -> ManifestFile {
    let text = held
        .iter()
        .find(|(each, _)| *each == path)
        .map_or("", |(_, text)| *text);
    manifest(path, text)
}

/// A relation that was read and has no row and no cause.
pub(crate) const fn nothing(relation: Relation) -> Wrote {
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
    relation: Relation::PackageDependency,
    reading: Reading {
        rows: &[&[
            contract::want_file("a/Cargo.toml"),
            contract::want_file("b/Cargo.toml"),
            contract::want_name("b"),
            contract::want_name("b"),
            contract::want_name("normal"),
            contract::want_name(""),
            contract::want_flag(false),
            contract::want_name("path"),
            contract::want_name(""),
            contract::want_flag(false),
            contract::want_name(""),
            contract::want_name(""),
            contract::want_name(""),
            contract::want_name(""),
            contract::want_name(""),
            contract::want_name(""),
        ]],
        causes: &[],
    },
};

/// `package_dependency` for the workspace of two members, `a` depending by version on `b`, which the workspace's `[patch]` puts in
/// its directory.
pub(crate) const A_DEPENDS_ON_PATCHED_B: Wrote = Wrote {
    relation: Relation::PackageDependency,
    reading: Reading {
        rows: &[&[
            contract::want_file("a/Cargo.toml"),
            contract::want_file("b/Cargo.toml"),
            contract::want_name("b"),
            contract::want_name("b"),
            contract::want_name("normal"),
            contract::want_name(""),
            contract::want_flag(false),
            contract::want_name("registry"),
            contract::want_name("0.1"),
            contract::want_flag(false),
            contract::want_name(""),
            contract::want_name(""),
            contract::want_name(""),
            contract::want_name(""),
            contract::want_name(""),
            contract::want_name("b"),
        ]],
        causes: &[],
    },
};

/// `workspace_member` for the workspace of two members.
pub(crate) const TWO_MEMBERS: Wrote = Wrote {
    relation: Relation::WorkspaceMember,
    reading: Reading {
        rows: &[
            &[
                contract::want_file("Cargo.toml"),
                contract::want_file("a/Cargo.toml"),
            ],
            &[
                contract::want_file("Cargo.toml"),
                contract::want_file("b/Cargo.toml"),
            ],
        ],
        causes: &[],
    },
};

/// `workspace_member` for the package `a` alone.
pub(crate) const A_ALONE: Wrote = Wrote {
    relation: Relation::WorkspaceMember,
    reading: Reading {
        rows: &[&[
            contract::want_file("a/Cargo.toml"),
            contract::want_file("a/Cargo.toml"),
        ]],
        causes: &[],
    },
};

/// Both manifest relations, read in part because the one manifest was refused.
pub(crate) const REFUSED: &[Wrote] = &[
    Wrote {
        relation: Relation::PackageDependency,
        reading: Reading {
            rows: &[],
            causes: &["`Cargo.toml` was refused: unclosed table, expected `]`"],
        },
    },
    Wrote {
        relation: Relation::WorkspaceMember,
        reading: Reading {
            rows: &[],
            causes: &["`Cargo.toml` was refused: unclosed table, expected `]`"],
        },
    },
];

/// Runs `body` with a borrowed `ProjectRequest<'_>` over disk for `manifests`, `notes`, `files`, and `relation`.
pub(crate) fn with_request<R>(
    manifests: &[ManifestFile],
    notes: &[Bytes],
    files: &[FilePath],
    relation: Relation,
    body: impl FnOnce(&ProjectRequest<'_>) -> R,
) -> R {
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(".".to_owned());
    let note_slices: Vec<ByteSlice<'_>> = notes.iter().map(ByteSlice::from).collect();
    let wanted = [relation];
    let request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Disk,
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
) -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject> {
    use_case_with_listing(held, link_state::factory::new(QuietKit))
}

/// Supply the same repository and selected domain workers to alternative numbering policies.
pub(crate) fn use_case_with_listing(
    held: Vec<(&'static str, &'static str)>,
    listing: impl LinkState,
) -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject> {
    let mut files: Vec<(String, String)> = held
        .into_iter()
        .map(|(path, text)| (path.to_owned(), text.to_owned()))
        .collect();
    for source in ["a/src/lib.rs", "a/src/b.rs", "a/src/c.rs"] {
        files.push((source.to_owned(), String::new()));
    }
    project::factory::new(
        RustProjectInputs {
            indexer: crate::factory::package_index(QuietKit),
            paths: crate::domain::paths::factory::new(QuietKit),
            platforms: crate::factory::platform_batch(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
            package_reader: crate::factory::package_reader(QuietKit),
            links: crate::factory::link_merger(QuietKit),
            manifest_roles: crate::domain::manifests::factory::new(
                QuietKit,
                ryo_language::author::concepts::files::factory::new(QuietKit),
            ),
        },
        RustProjectAdapters {
            manifest: toml::factory::new(QuietKit),
            open_repository: move |_: &RootPath| RepositoryFake {
                files: files.clone(),
            },
            matching: globset::factory::new(QuietKit),
            scheduler: JobSchedulingFake(()),
            conditions: cargo_platform::factory::new(QuietKit),
            notes: postcard::factory::new(QuietKit),
            instruments: QuietKit,
        },
        listing,
    )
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

/// Resolve the repository, then call the selected item's own typed reader and decode every row.
pub(crate) fn read_item<Item, W>(worker: &W, case: RepositoryCase) -> Result<Wrote, ProjectError>
where
    W: ManifestServicePort,
    Item: ManifestItem<W, ProjectFileRows, Derived = Linked>,
    CatalogMembership: From<[Item::Relation; 0]>,
    ProjectFileRows: Rows<<Item::Relation as RelationsItem>::Row>,
{
    read_inventory::<Item, W>(worker, case, Inventory::Original)
}

#[derive(Clone, Copy)]
pub(super) enum Inventory {
    Original,
    WithUnrelatedFile,
}

pub(super) fn read_inventory<Item, W>(
    worker: &W,
    case: RepositoryCase,
    inventory: Inventory,
) -> Result<Wrote, ProjectError>
where
    W: ManifestServicePort,
    Item: ManifestItem<W, ProjectFileRows, Derived = Linked>,
    CatalogMembership: From<[Item::Relation; 0]>,
    ProjectFileRows: Rows<<Item::Relation as RelationsItem>::Row>,
{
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
            vec![Bytes::default()],
            vec![FilePath::from("Cargo.toml".to_owned())],
        ),
    };
    if matches!(inventory, Inventory::WithUnrelatedFile) {
        files.insert(0, FilePath::from("000.txt".to_owned()));
        notes.insert(0, Bytes::default());
    }
    let manifests: Vec<_> = held
        .iter()
        .map(|(path, text)| manifest(path, text))
        .collect();
    let project = use_case(held);
    let relation = Item::Relation::RELATION;
    with_request(&manifests, &notes, &files, relation, |request| {
        let resolved = project.resolve(request)?;
        let mut symbols = Symbols::default();
        let mut out = Collect::default();
        let mut rows = ProjectFileRows::default();
        let ManifestReader::Declared { read, .. } = Item::READER;
        read(
            worker,
            &ManifestInput {
                request,
                derived: &resolved.derived,
            },
            &mut symbols,
            ManifestSink::from(&mut rows),
        );
        out.deliver(&mut rows);
        // The aggregate formatter deduplicates causes. Inspect raw reports before formatting.
        if matches!(case, RepositoryCase::Broken) {
            assert_eq!(out.partials_at, []);
            let expects_refusal = matches!(
                relation,
                Relation::FilePackage | Relation::PackageDependency | Relation::WorkspaceMember
            );
            assert_eq!(out.partials.len(), usize::from(expects_refusal));
            for (reported, _, missing) in &out.partials {
                assert_eq!(*reported, relation);
                assert_eq!(*missing, ryo_language::Missing::Any);
            }
        }
        let paths: Vec<_> = files
            .iter()
            .chain(&resolved.unlisted)
            .map(AsRef::<str>::as_ref)
            .collect();
        Ok(Wrote {
            relation,
            reading: contract::written(
                &out,
                &symbols,
                (&paths, &[b'x'; 32]),
                (SourcePath::from("a/src/b.rs"), relation),
                &[],
            ),
        })
    })
}

/// Retain the repository layout but deny resolution of relative paths and pending answers.
pub(crate) struct RestrictedPaths<P>(pub(crate) P);

impl<P: Paths> Paths for RestrictedPaths<P> {
    fn present<T>(&self, section: Section<T>) -> SectionPresence<T> {
        self.0.present(section)
    }

    fn directory_of(&self, path: &RepoPath) -> RepoPath {
        self.0.directory_of(path)
    }

    fn name_of(&self, path: &RepoPath) -> EntryName {
        self.0.name_of(path)
    }

    fn join(&self, _: &RepoPath, _: &Relative) -> JoinedPath {
        JoinedPath::Outside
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

    fn lexical_join(&self, _: &RepoPath, _: &Relative) -> JoinedPath {
        JoinedPath::Outside
    }

    fn found_above(&self, directory: &RepoPath, height: Height, name: &EntryName) -> RepoPath {
        self.0.found_above(directory, height, name)
    }

    fn told<K, V>(&self, asked: &mut Asked<K, V>, key: &K) -> KnownAnswer<V>
    where
        K: Ord + Clone,
        V: Clone,
    {
        self.0.told(asked, key)
    }

    fn settlement_of<K, V>(&self, asked: &Asked<K, V>) -> Settlement
    where
        K: Ord,
    {
        self.0.settlement_of(asked)
    }

    fn entries_among(
        &self,
        files: &[FilePath],
        supplied: &[ManifestFile],
        directory: &RepoPath,
    ) -> DirectoryEntries {
        self.0.entries_among(files, supplied, directory)
    }

    fn pending<K, V>(&self, asked: &mut Asked<K, V>) -> PendingKeys<K>
    where
        K: Ord,
    {
        asked.wanted.clear();
        PendingKeys::default()
    }

    fn supply_of(&self, manifests: &[ManifestFile]) -> ManifestSupply {
        self.0.supply_of(manifests)
    }
    fn linking_of(&self, wanted: &[Relation]) -> PathLinking {
        self.0.linking_of(wanted)
    }
}

/// A source that reports no dependencies for any manifest.
pub(crate) struct NoDeclarations;

impl ReadDeclarations for NoDeclarations {
    fn declared_of(
        &self,
        _directory: &RepoPath,
        _manifest: &Manifest,
        _shared: Shared<'_>,
        _platforms: &mut Asked<Platform, PlatformCondition>,
    ) -> DeclaredDependencies {
        DeclaredDependencies::default()
    }
}

/// Select the production manifest worker for item tests.
pub(crate) fn worker() -> impl ManifestServicePort {
    let table = ryo_language::author::concepts::symbol_table::factory::new(
        ryo_provider_fixtures::terms(QuietKit),
        QuietKit,
    );
    ryo_language::connection::concepts::manifest::factory::new(QuietKit, table)
}

/// Attach the catalog of supported manifest operations to the chosen test project.
pub(crate) fn linked_project(
    provider: impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject>,
) -> impl LinkedServicePort {
    ryo_language::project::concepts::linked::factory::new(
        provider,
        RustManifests,
        worker(),
        ryo_language::project::concepts::project_entry::factory::new(QuietKit),
    )
}
