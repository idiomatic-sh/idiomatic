//! What the `project` use case promises: it names `go.mod` and `go.work`, reads the modules the manifests declare through the port,
//! refuses a manifest the tool cannot read without stopping the run, and links the files only when a relation of the links is asked
//! for.

use super::fixtures;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::manifest as projects;
use ryo_language::AbsenceCause;
use ryo_language::Relation;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;
use ryo_language::connection::types::Coverage;
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;
/// Whether the run asks for a relation of the links between the files.
#[derive(Clone, Copy, Debug)]
enum Asked {
    /// It asks for `source_dependency`.
    Links,
    /// It asks for none.
    Nothing,
}

/// The files a repository holds, each with its path and its text, and what the run asks for.
type Input = (&'static [(&'static str, &'static str)], Asked);
/// How many manifests it names, how many modules the manifests declared, how many it refused and how many files it examined.
type Value = (usize, usize, usize, usize);
/// Project error type.
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("names_two_manifests_and_a_repository_without_one_gives_no_module"),
        word: Word::Succeeds,
        input: || (&[], Asked::Nothing),
        expect: Expect::Value((2, 0, 0, 0)),
    },
    Case {
        name: CaseName("a_manifest_that_names_a_module_declares_one"),
        word: Word::Succeeds,
        input: || (&[("go.mod", "module example.com/demo\n")], Asked::Nothing),
        expect: Expect::Value((2, 1, 0, 0)),
    },
    Case {
        name: CaseName("a_manifest_the_tool_cannot_read_is_refused_and_the_run_goes_on"),
        word: Word::Succeeds,
        input: || {
            (
                &[
                    ("a/go.mod", "module example.com/a\n)\n"),
                    ("go.mod", "module example.com/demo\n"),
                ],
                Asked::Nothing,
            )
        },
        expect: Expect::Value((2, 1, 1, 0)),
    },
    Case {
        name: CaseName("a_file_that_is_not_a_manifest_is_not_read"),
        word: Word::Succeeds,
        input: || {
            (
                &[("README.md", "module example.com/demo\n")],
                Asked::Nothing,
            )
        },
        expect: Expect::Value((2, 0, 0, 0)),
    },
    Case {
        name: CaseName("the_go_files_are_examined_when_a_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || {
            (
                &[
                    ("a.go", "package a\n"),
                    ("go.mod", "module example.com/demo\n"),
                ],
                Asked::Links,
            )
        },
        expect: Expect::Value((2, 1, 0, 1)),
    },
    Case {
        name: CaseName("the_files_are_not_linked_when_no_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || {
            (
                &[
                    ("a.go", "package a\n"),
                    ("go.mod", "module example.com/demo\n"),
                ],
                Asked::Nothing,
            )
        },
        expect: Expect::Value((2, 1, 0, 0)),
    },
];

/// Runs one `project` use case scenario.
fn subject((files, asked): Input) -> Result<Value, Failure> {
    let linked = ryo_language::link!(@project fixtures::fake_project(),QuietKit,crate::lib_test::wiring::table(QuietKit));
    assert_eq!(
        linked.coverage(Relation::PackageDependency),
        Coverage::Answers
    );
    assert_eq!(
        linked.coverage(Relation::WorkspaceMember),
        Coverage::Answers
    );
    assert_eq!(
        linked.coverage(Relation::SourceDependency),
        Coverage::Answers
    );
    assert_eq!(
        linked.coverage(Relation::ManifestDiagnostic),
        Coverage::Answers
    );
    assert_eq!(linked.coverage(Relation::FilePackage), Coverage::Answers);
    assert_eq!(linked.coverage(Relation::AnalyzedSource), Coverage::Answers);
    assert_eq!(
        linked.coverage(Relation::ModuleIdentity),
        Coverage::Absent(AbsenceCause::NotYetRead)
    );
    assert_eq!(
        linked.coverage(Relation::ProjectNamespaceMembership),
        Coverage::Absent(AbsenceCause::NotYetRead)
    );
    let contract = fixtures::fake_project();
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let manifests: Vec<ManifestFile> = files
        .iter()
        // The manifests are the files the language names as its manifests, as the engine hands them over, whether or not the
        // language also reads them as source (a `go.mod` is both).
        .filter(|(path, _)| {
            let name = path.rsplit('/').next().unwrap_or(path);
            contract
                .manifests()
                .iter()
                .any(|manifest| <&str>::from(*manifest) == name)
        })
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
    let wanted = match asked {
        Asked::Links => vec![Relation::SourceDependency],
        Asked::Nothing => Vec::new(),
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
        wanted: &wanted,
    })?;
    Ok((
        contract.manifests().len(),
        resolved.derived.modules.manifests.len(),
        resolved.refused.len(),
        resolved.derived.analyzed.len(),
    ))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
