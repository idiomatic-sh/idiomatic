//! What every `module_context` adapter must pass.
use crate::cases::{Case, CaseName, Expect, Word};
use crate::outbound::module_context::interface::ModuleContextOutboundPort;
use crate::{cases, selects};
use ryo_language::Relation;
use ryo_language::author::types::DependencyFingerprint;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectDependencyState;
use ryo_language::author::types::ProjectInventoryCompleteness;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;

/// A root no disk lookup can use: a Given request must never touch it.
const UNUSABLE_ROOT: &str = "invalid\0disk-root";
/// A source file of a package with a marker beside it.
const PACKAGE_MARKER: &str = "pkg/__init__.py";
/// A module of that package.
const PACKAGE_MODULE: &str = "pkg/mod.py";
/// The dotted name the module is known by.
const PACKAGE_MODULE_NAME: &str = "pkg.mod";

/// What a row of the contract asks of an adapter.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Ask {
    /// A Given lookup of a file with no package marker.
    Standalone,
    /// A Given lookup of a marker and a module whose root name is unknown.
    UnnamedRoot,
    /// A Given lookup of a module in a package with a known name.
    NamedPackage,
    /// A Disk lookup whose marker cannot be inspected.
    UnusableDiskRoot,
}

/// How a lookup settled, without any filesystem observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    /// No row, nothing missing, nothing consulted.
    Standalone,
    /// No row because a root name is unknown, nothing consulted.
    UnknownRoot,
    /// Rows known, nothing missing, nothing consulted.
    Named,
    /// Any other outcome.
    Unexpected,
}

/// The contract's rows: a name, one case word, a question and the expected answer or error variant. Every implementation runs them.
pub(crate) const CASES: &[Case<Ask, Settled, ProjectError>] = &[
    Case {
        name: CaseName("a_given_file_with_no_marker_is_standalone_and_nothing_is_consulted"),
        word: Word::Succeeds,
        input: || Ask::Standalone,
        expect: Expect::Value(Settled::Standalone),
    },
    Case {
        name: CaseName("a_given_marker_without_a_root_name_is_partial"),
        word: Word::Succeeds,
        input: || Ask::UnnamedRoot,
        expect: Expect::Value(Settled::UnknownRoot),
    },
    Case {
        name: CaseName("a_given_package_names_its_modules"),
        word: Word::Succeeds,
        input: || Ask::NamedPackage,
        expect: Expect::Value(Settled::Named),
    },
    Case {
        name: CaseName("a_disk_lookup_that_cannot_inspect_a_marker_is_a_context_error"),
        word: Word::Refuses,
        input: || Ask::UnusableDiskRoot,
        expect: Expect::PythonManifestRefusal(|error| {
            selects!(error, ProjectError::Context { .. })
        }),
    },
];

/// Owned buffers backing a borrowed `ProjectRequest` for `module_context` contract tests.
pub(crate) struct OwnedRequest {
    /// Repository access mode.
    pub(crate) repository: Repository,
    /// Repository root path.
    pub(crate) root: RootPath,
    /// Search scope.
    pub(crate) search_scope: ProjectSearchScope,
    /// Given inventory.
    pub(crate) given_inventory: GivenProjectInventory,
    /// Observed entries.
    pub(crate) observed_entries: ObservedEntries,
    /// Repository files.
    pub(crate) files: Vec<FilePath>,
    /// Wanted relations.
    pub(crate) wanted: Vec<Relation>,
}

impl OwnedRequest {
    /// Borrows this owned test fixture as a `ProjectRequest`.
    pub(crate) fn as_request(&self) -> ProjectRequest<'_> {
        ProjectRequest {
            search_scope: &self.search_scope,
            given_inventory: &self.given_inventory,
            observed_entries: &self.observed_entries,
            root: &self.root,
            repository: self.repository,
            manifests: &[],
            files: &self.files,
            notes: &[],
            wanted: &self.wanted,
        }
    }
}

/// The request that looks the files up in a repository of the given kind.
pub(crate) fn request(repository: Repository, files: &[&str]) -> OwnedRequest {
    OwnedRequest {
        search_scope: ProjectSearchScope::default(),
        given_inventory: GivenProjectInventory {
            entries: Vec::new(),
            completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
        },
        observed_entries: ObservedEntries::default(),
        root: RootPath::from(String::from(UNUSABLE_ROOT)),
        repository,
        files: files
            .iter()
            .map(|path| FilePath::from((*path).to_owned()))
            .collect(),
        wanted: vec![Relation::ModuleIdentity],
    }
}

/// Runs the contract's rows against one implementation.
///
/// # Panics
///
/// When the implementation breaks the contract.
pub(crate) fn check(adapter: &impl ModuleContextOutboundPort) {
    let subject = |ask: Ask| -> Result<Settled, ProjectError> {
        let (repository, files): (Repository, &[&str]) = match ask {
            Ask::Standalone => (Repository::Given, &["mod.py"]),
            Ask::UnnamedRoot => (Repository::Given, &["__init__.py", "mod.py"]),
            Ask::NamedPackage => (Repository::Given, &[PACKAGE_MARKER, PACKAGE_MODULE]),
            Ask::UnusableDiskRoot => (Repository::Disk, &["mod.py"]),
        };
        let owned = request(repository, files);
        let contexts = adapter.resolve(&owned.as_request())?;
        let has_consulted = !contexts.consulted.is_empty()
            && contexts.consulted.iter().all(|dep| match dep.state {
                ProjectDependencyState::Present(fp) => fp != DependencyFingerprint::from(0_u128),
                ProjectDependencyState::Missing => true,
            });
        Ok(
            match (contexts.rows.is_empty(), contexts.partial.0, has_consulted) {
                (true, false, true) => Settled::Standalone,
                (true, true, true) => Settled::UnknownRoot,
                (false, false, true) => {
                    assert_eq!(contexts.rows[1].path.0, PACKAGE_MODULE_NAME);
                    Settled::Named
                }
                _ => Settled::Unexpected,
            },
        )
    };
    cases::run(CASES, Word::Succeeds, subject);
    cases::run(CASES, Word::Refuses, subject);
    let unreadable = request(Repository::Disk, &["mod.py"]);
    assert_eq!(
        adapter.directory_presence(&unreadable.as_request(), &FilePath::from("pkg".to_owned())),
        crate::domain::project_namespace::types::ObservedPresence::Unobserved,
        "directory_presence must return Unobserved when the root is not an existing directory"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
