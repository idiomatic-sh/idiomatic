//! Project resolution preserves valid manifests, reports malformed manifests, and links the files only when a relation of the links
//! is asked for.
use super::fixtures;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::manifest as projects;
use crate::fixtures::manifest::WORKSPACE;
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use ryo_language::Relation;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::connection::errors::ProjectError;

use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;

/// Whether the run asks for a relation of the links between the files.
#[derive(Clone, Copy, Debug)]
enum Asked {
    /// It asks for `source_dependency`.
    Links,
    /// It asks for `package_dependency` (manifests only, no source links).
    PackagesOnly,
}

/// The files of a repository, each with its path and its text, and what the run asks for.
type Input = (&'static [(&'static str, &'static str)], Asked);
/// How many manifests it names, how many packages it declared, how many it refused and how many files it examined.
type Value = (usize, usize, usize, usize);
type Failure = ProjectError;

/// Only the second path is claimed. Both the fake and real reader must refuse its contents.
const BASENAMES: &[(&str, &str)] = &[("otherpackage.json", "{}"), ("app/package.json", "invalid")];

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("npm_manifests_and_configs"),
        word: Word::Succeeds,
        input: || (WORKSPACE, Asked::PackagesOnly),
        expect: Expect::Value((3, 6, 0, 0)),
    },
    Case {
        name: CaseName("the_files_are_examined_when_a_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || (WORKSPACE, Asked::Links),
        expect: Expect::Value((3, 6, 0, 2)),
    },
    Case {
        name: CaseName("only_the_exact_basename_is_claimed"),
        word: Word::Succeeds,
        input: || (BASENAMES, Asked::PackagesOnly),
        expect: Expect::Value((3, 0, 1, 0)),
    },
    Case {
        name: CaseName("broken_manifest_is_reported"),
        word: Word::Succeeds,
        input: || {
            (
                &[("package.json", "{}"), ("broken/package.json", "{")],
                Asked::PackagesOnly,
            )
        },
        expect: Expect::Value((3, 1, 1, 0)),
    },
];

fn subject((files, asked): Input) -> Result<Value, Failure> {
    let language = projects::project();
    let wanted = match asked {
        Asked::Links => vec![Relation::SourceDependency],
        Asked::PackagesOnly => vec![Relation::PackageDependency],
    };
    let owned = projects::request(files, wanted);
    let resolved = owned.with_request(|req| language.resolve(req))?;
    Ok((
        language.manifests().len(),
        resolved.derived.packages.entries.len(),
        resolved.refused.len(),
        resolved.derived.analyzed.len(),
    ))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
    let owned = projects::request(&[("package.json", "{}")], vec![Relation::PackageDependency]);
    let counts = owned
        .with_request(|req| fixtures::fake_resolve_counts(ManifestReadingFake::default(), req));
    assert_eq!(counts, Ok((1, 0)));
    let mixed = projects::request(BASENAMES, vec![Relation::PackageDependency]);
    let mixed_counts = mixed
        .with_request(|req| fixtures::fake_resolve_counts(ManifestReadingFake::default(), req));
    assert_eq!(mixed_counts, Ok((0, 1)));
    let custom = fixtures::fake_project(
        ManifestReadingFake::default(),
        SelectedContext {
            replacement: [EntryObservation {
                path: FilePath::from("selected".to_owned()),
                state: ObservedEntryState::Directory,
            }],
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
    );
    let result = owned
        .with_request(|req| custom.resolve(req))
        .expect("valid project");
    assert_eq!(
        result.observed_entries,
        [EntryObservation {
            path: FilePath::from("selected".to_owned()),
            state: ObservedEntryState::Directory
        }]
    );
}

/// Supply a distinct receipt through the project's injected observation policy.
struct SelectedContext<C> {
    /// The receipt supplied by the test instead of the request.
    replacement: [EntryObservation; 1],
    /// Resolve individual paths through the ordinary context.
    context: C,
}

impl<C: ProjectContextServicePort> ProjectContextServicePort for SelectedContext<C> {
    fn receipt<'a>(&'a self, _: &'a ObservedEntries) -> &'a [EntryObservation] {
        &self.replacement
    }

    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState {
        self.context.state(entries, path)
    }
}
