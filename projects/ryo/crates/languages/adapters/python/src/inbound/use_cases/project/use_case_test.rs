//! What the `project` use case promises: it names `pyproject.toml`, reads the packages the manifests declare through the port,
//! refuses a manifest the tool cannot read without stopping the run, links the files only when a relation of the links is asked
//! for, and matches batched observations against the returned project receipt.
use super::fixtures;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::types::{FilePlacement, Wiring, WorkspaceMembership};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::project as projects;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::ProjectDependencyState;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;
use ryo_language::connection::types::Recognition;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;
use ryo_language::walk::concepts::language::interface::LanguageServicePort as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Whether the run asks for a relation of the links between the files.
#[derive(Clone, Copy, Debug)]
enum Asked {
    /// It asks for none.
    Nothing,
    /// It asks for package dependency projection.
    Packages,
}

/// What a row runs.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// The contract over the files a repository holds, each with its path and its text, and what the run asks for.
    Files(&'static [(&'static str, &'static str)], Asked),
    /// Reuse the production project with different file lists and selected relations.
    PackageRows,
    /// Consulted includes survive later adapter calls.
    Receipts,
    /// Classify an explicit input using the production manifest registry.
    PrimaryRole(&'static str),
}

/// What a row observed.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// How many manifests the run names, how many packages the manifests declared, how many it refused and how many
    /// files it examined.
    Counts(usize, usize, usize, usize),
    /// Wiring, workspace, placement and membership calls for three successive requests.
    PackageCalls([[usize; 4]; 3]),
    /// Number of retained consulted includes.
    Includes(usize),
    /// The primary role for an explicitly selected file.
    Role(PrimaryFileRole),
}

type Input = Ask;
type Value = Answer;
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reads_keep_prior_manifest_receipts"),
        word: Word::Succeeds,
        input: || Ask::Receipts,
        expect: Expect::Value(Answer::Includes(2)),
    },
    Case {
        name: CaseName("package_rows_follow_current_files_and_demand"),
        word: Word::Succeeds,
        input: || Ask::PackageRows,
        expect: Expect::Value(Answer::PackageCalls([
            [1, 0, 0, 1],
            [1, 1, 0, 2],
            [0, 0, 1, 0],
        ])),
    },
    Case {
        name: CaseName("names_one_manifest_and_a_repository_without_one_gives_no_package"),
        word: Word::Succeeds,
        input: || Ask::Files(&[], Asked::Nothing),
        expect: Expect::Value(Answer::Counts(1, 0, 0, 0)),
    },
    Case {
        name: CaseName("a_manifest_that_names_a_package_declares_one"),
        word: Word::Succeeds,
        input: || {
            Ask::Files(
                &[("pyproject.toml", "[project]\nname = \"demo\"\n")],
                Asked::Packages,
            )
        },
        expect: Expect::Value(Answer::Counts(1, 1, 0, 0)),
    },
    Case {
        name: CaseName("a_manifest_the_tool_cannot_read_is_refused_and_the_run_goes_on"),
        word: Word::Succeeds,
        input: || {
            Ask::Files(
                &[
                    ("a/pyproject.toml", "[project\nname"),
                    ("pyproject.toml", "[project]\nname = \"demo\"\n"),
                ],
                Asked::Packages,
            )
        },
        expect: Expect::Value(Answer::Counts(1, 1, 1, 0)),
    },
    Case {
        name: CaseName("a_file_that_is_not_a_manifest_is_not_read"),
        word: Word::Succeeds,
        input: || {
            Ask::Files(
                &[("README.md", "[project]\nname = \"demo\"\n")],
                Asked::Nothing,
            )
        },
        expect: Expect::Value(Answer::Counts(1, 0, 0, 0)),
    },
    Case {
        name: CaseName("the_files_are_not_linked_when_no_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || {
            Ask::Files(
                &[
                    ("a.py", ""),
                    ("pyproject.toml", "[project]\nname = \"demo\"\n"),
                ],
                Asked::Packages,
            )
        },
        expect: Expect::Value(Answer::Counts(1, 1, 0, 0)),
    },
    Case {
        name: CaseName("explicit_root_manifest"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("pyproject.toml"),
        expect: Expect::Value(Answer::Role(PrimaryFileRole::Configuration)),
    },
    Case {
        name: CaseName("explicit_nested_manifest"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("pkg/pyproject.toml"),
        expect: Expect::Value(Answer::Role(PrimaryFileRole::Configuration)),
    },
    Case {
        name: CaseName("explicit_alternative_manifest"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("Pipfile"),
        expect: Expect::Value(Answer::Role(PrimaryFileRole::Configuration)),
    },
    Case {
        name: CaseName("explicit_source_module"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("invalid.py"),
        expect: Expect::Value(Answer::Role(PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_explicit_text"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("input.txt"),
        expect: Expect::Value(Answer::Role(PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_stub"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("module.pyi"),
        expect: Expect::Value(Answer::Role(PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_manifest_with_suffix"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("pyproject.toml.py"),
        expect: Expect::Value(Answer::Role(PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_unrelated_toml"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("other.toml"),
        expect: Expect::Value(Answer::Role(PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_unregistered_lockfile"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("poetry.lock"),
        expect: Expect::Value(Answer::Role(PrimaryFileRole::Source)),
    },
];

/// Runs the contract over the row's files, or the scenario the row names.
fn subject(ask: Input) -> Result<Value, Failure> {
    let (files, asked) = match ask {
        Ask::Receipts => return receipts(),
        Ask::PackageRows => return package_rows_follow_current_files_and_demand(),
        Ask::PrimaryRole(path) => {
            return Ok(Answer::Role(
                crate::fixtures::contracts::project().primary_role(SourcePath::from(path)),
            ));
        }
        Ask::Files(files, asked) => (files, asked),
    };
    let contract = fixtures::fake_contract();
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let language = crate::domain::language::factory::new(QuietKit);
    let manifests: Vec<ManifestFile> = files
        .iter()
        .filter(|(path, _)| language.recognizes(SourcePath::from(*path)) == Recognition::Declines)
        .map(|(path, text)| ManifestFile {
            path: FilePath::from((*path).to_owned()),
            text: ManifestText::from((*text).to_owned()),
        })
        .collect();
    let file_paths: Vec<FilePath> = files
        .iter()
        .map(|(path, _)| FilePath::from((*path).to_owned()))
        .collect();
    let owned_notes: Vec<Bytes> = files
        .iter()
        .map(|(path, text)| projects::notes_of(path, text))
        .collect();
    let note_slices: Vec<ByteSlice<'_>> = owned_notes.iter().map(ByteSlice::from).collect();
    let wanted: &[Relation] = match asked {
        Asked::Nothing => &[],
        Asked::Packages => &[Relation::PackageDependency],
    };
    let resolved = contract.resolve(&ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Disk,
        root: &root,
        manifests: &manifests,
        files: &file_paths,
        notes: &note_slices,
        wanted,
    })?;
    Ok(Answer::Counts(
        contract.manifests().len(),
        resolved.derived.packages.packages.len(),
        resolved.refused.len(),
        resolved.derived.analyzed.len(),
    ))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

/// Count the four package passes on the kit selected by the production project factory.
#[derive(Clone, Debug, Default)]
struct ProjectKit(Arc<[AtomicUsize; 4]>);

impl ProjectKit {
    fn take_calls(&self) -> [usize; 4] {
        self.0
            .each_ref()
            .map(|count| count.swap(0, Ordering::SeqCst))
    }
}

impl Instruments for ProjectKit {
    type Start = ();

    fn enter(&self, point: PointName) {
        let points = [
            "ryo_python::domain::dependencies::service::DependencyReader.wirings_in",
            "ryo_python::domain::packages::service::PackageReader.holdings_in",
            "ryo_python::domain::packages::service::PackageReader.placed_in",
            "ryo_python::domain::patterns::service::WorkspaceMatcher.members_of",
        ];
        for (name, calls) in points.into_iter().zip(self.0.iter()) {
            if PointName::from(name) == point {
                let _previous = calls.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

fn package_rows_follow_current_files_and_demand() -> Result<Value, Failure> {
    let kit = ProjectKit::default();
    let project = crate::factory::build_project(
        kit.clone(),
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
        &crate::fixtures::contracts::ordinary(kit.clone()),
    );
    let manifests = [
        ManifestFile {
            path: FilePath::from("lib/pyproject.toml".to_owned()),
            text: ManifestText::from("[project]\nname = 'lib'".to_owned()),
        },
        ManifestFile {
            path: FilePath::from("pyproject.toml".to_owned()),
            text: ManifestText::from("[project]\nname = 'app'\ndependencies = ['lib']\n[tool.uv.workspace]\nmembers = ['lib']".to_owned()),
        },
    ];
    let resolve = |files: &[FilePath], wanted: &[Relation]| {
        project.resolve(&ProjectRequest {
            search_scope: &ProjectSearchScope::default(),
            given_inventory: &GivenProjectInventory::default(),
            observed_entries: &ObservedEntries::default(),
            repository: Repository::Disk,
            root: &RootPath::from(String::new()),
            manifests: &manifests,
            files,
            notes: &vec![ByteSlice::from(&[][..]); files.len()],
            wanted,
        })
    };
    let first =
        ["lib/pyproject.toml", "pyproject.toml"].map(|path| FilePath::from(path.to_owned()));
    let second = ["app.py", "lib/pyproject.toml", "pyproject.toml"]
        .map(|path| FilePath::from(path.to_owned()));
    let edges = |rows: &[Wiring]| {
        rows.iter()
            .map(|row| (row.source, row.target))
            .collect::<Vec<_>>()
    };
    let initial = resolve(&first, &[Relation::PackageDependency])?.derived;
    assert_eq!(initial.placements.rows, vec![]);
    assert_eq!(initial.holdings.rows, vec![]);
    assert_eq!(
        edges(&initial.wirings.rows),
        vec![(FileId::from(1), FileId::from(0))]
    );
    let dependency_calls = kit.take_calls();

    let next = resolve(
        &second,
        &[Relation::PackageDependency, Relation::WorkspaceMember],
    )?
    .derived;
    assert_eq!(
        edges(&next.wirings.rows),
        vec![(FileId::from(2), FileId::from(1))]
    );
    assert_eq!(next.placements.rows, vec![]);
    assert_eq!(
        next.holdings.rows,
        vec![WorkspaceMembership {
            workspace: FileId::from(2),
            package: FileId::from(1)
        }]
    );
    let combined_calls = kit.take_calls();

    let ownership = resolve(&second, &[Relation::FilePackage])?.derived;
    assert_eq!(ownership.wirings.rows, vec![]);
    assert_eq!(ownership.holdings.rows, vec![]);
    assert_eq!(
        ownership.placements.rows,
        vec![
            FilePlacement {
                path: FileId::from(0),
                package: FileId::from(2)
            },
            FilePlacement {
                path: FileId::from(1),
                package: FileId::from(1)
            },
            FilePlacement {
                path: FileId::from(2),
                package: FileId::from(2)
            }
        ]
    );
    Ok(Answer::PackageCalls([
        dependency_calls,
        combined_calls,
        kit.take_calls(),
    ]))
}

/// Use the production selection so a partial manifest registry cannot pass this case.
fn receipts() -> Result<Value, Failure> {
    let project = crate::fixtures::contracts::project();
    let names: Vec<_> = project
        .manifests()
        .iter()
        .copied()
        .map(<&str>::from)
        .collect();
    assert_eq!(
        names,
        [
            "pyproject.toml",
            "requirements.txt",
            "requirements-dev.txt",
            "requirements-test.txt",
            "requirements-prod.txt",
            "requirements-docs.txt",
            "Pipfile"
        ]
    );
    let manifests = [
        ("requirements.txt", "-r absent-runtime.txt"),
        ("requirements-dev.txt", "-r absent-dev.txt"),
        ("pyproject.toml", "[project]\nname = 'app'"),
    ]
    .map(|(path, text)| ManifestFile {
        path: FilePath::from(path.to_owned()),
        text: ManifestText::from(text.to_owned()),
    });
    let files = manifests.each_ref().map(|file| file.path.clone());
    let result = project.resolve(&ProjectRequest {
        search_scope: &ProjectSearchScope::default(),
        given_inventory: &GivenProjectInventory::default(),
        observed_entries: &ObservedEntries::default(),
        repository: Repository::Disk,
        root: &RootPath::from(String::new()),
        manifests: &manifests,
        files: &files,
        notes: &[ByteSlice::from(&[][..]); 3],
        wanted: &[Relation::ManifestDiagnostic, Relation::PackageDependency],
    })?;
    let observed: Vec<_> = result
        .consulted
        .iter()
        .map(|entry| (entry.path.as_ref(), &entry.state))
        .collect();
    assert_eq!(
        observed,
        [
            ("absent-dev.txt", &ProjectDependencyState::Missing),
            ("absent-runtime.txt", &ProjectDependencyState::Missing)
        ]
    );
    Ok(Answer::Includes(result.consulted.len()))
}
