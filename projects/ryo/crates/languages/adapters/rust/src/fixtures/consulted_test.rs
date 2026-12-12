//! The files the `project` contract reads beyond the manifests it is handed, by where they lie around a repository.

use super::contract::{Collect, Reading, read_project, written};
use super::contracts::project;
use super::project::manifest;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::SHOWN;
use ryo_language::{ProjectDependencyState, RootPath};

/// What the contract fails with.
type Failure = ryo_language::ProjectError;

/// Where the files the contract reads beyond the manifests it is handed lie around a repository on the disk.
#[derive(Clone, Copy)]
enum Around {
    /// A workspace whose member's manifest is not handed, with a `.cargo/config.toml` in the root and one above it.
    Configured,
    /// The same workspace, with no Cargo configuration.
    Unconfigured,
    /// The same workspace, with only the legacy `.cargo/config` in the directory above it.
    Legacy,
    /// Both `.cargo/config` and `.cargo/config.toml` exist: Cargo prefers `.cargo/config`.
    BothConfigs,
    /// A workspace listing a member whose `Cargo.toml` is missing from disk (B4: recorded as `Missing`).
    MissingMember,
}

/// The rows of the files the contract reads beyond the manifests it is handed: each is answered by
/// `path:present` or `path:missing` from the root.
const CONSULTED: &[Case<Around, &'static [&'static str], Failure>] = &[
    Case {
        name: CaseName(
            "the_configurations_found_above_and_in_the_repository_and_the_manifests_read_from_the_disk_are_consulted",
        ),
        word: Word::Succeeds,
        input: || Around::Configured,
        expect: Expect::Value(&[
            "../.cargo/config:missing",
            "../.cargo/config.toml:present",
            ".cargo/config:missing",
            ".cargo/config.toml:present",
            "inside/Cargo.toml:present",
        ]),
    },
    Case {
        name: CaseName(
            "with_no_configuration_the_places_looked_in_and_the_manifests_read_from_the_disk_are_consulted",
        ),
        word: Word::Succeeds,
        input: || Around::Unconfigured,
        expect: Expect::Value(&[
            "../.cargo/config:missing",
            "../.cargo/config.toml:missing",
            ".cargo/config:missing",
            ".cargo/config.toml:missing",
            "inside/Cargo.toml:present",
        ]),
    },
    Case {
        name: CaseName("with_only_the_older_configuration_it_shadows_config_toml_at_that_height"),
        word: Word::Succeeds,
        input: || Around::Legacy,
        expect: Expect::Value(&[
            "../.cargo/config:present",
            ".cargo/config:missing",
            ".cargo/config.toml:missing",
            "inside/Cargo.toml:present",
        ]),
    },
    Case {
        name: CaseName("when_both_config_and_config_toml_exist_legacy_config_takes_precedence"),
        word: Word::Succeeds,
        input: || Around::BothConfigs,
        expect: Expect::Value(&[
            "../.cargo/config:missing",
            "../.cargo/config.toml:missing",
            ".cargo/config:present",
            "inside/Cargo.toml:present",
        ]),
    },
    Case {
        name: CaseName("a_missing_member_manifest_is_recorded_as_missing_in_consulted"),
        word: Word::Succeeds,
        input: || Around::MissingMember,
        expect: Expect::Value(&["missing/Cargo.toml:missing"]),
    },
];

/// The files the contract consulted reading a workspace in a directory beside what `around` says: what lies more than one directory
/// above the root is the machine's, not the case's, and is left out.
fn consulted(around: Around) -> Result<&'static [&'static str], Failure> {
    let Ok(above) = tempfile::tempdir() else {
        return Err(ryo_language::ProjectError::Context {
            reason: ryo_language::ToolMessage::from("tempdir failed".to_owned()),
        });
    };
    let write = |path: &str, text: &str| {
        let at = above.path().join(path);
        if let Some(parent) = at.parent() {
            drop(std::fs::create_dir_all(parent));
        }
        drop(std::fs::write(at, text));
    };
    let workspace = if matches!(around, Around::MissingMember) {
        "[workspace]\nmembers = [\"missing\"]\n"
    } else {
        "[workspace]\nmembers = [\"inside\"]\n"
    };
    write("repository/Cargo.toml", workspace);
    if !matches!(around, Around::MissingMember) {
        write(
            "repository/inside/Cargo.toml",
            "[package]\nname = \"inside\"\n",
        );
    }
    if matches!(around, Around::Legacy) {
        write(".cargo/config", "[build]\ntarget-dir = \"out\"\n");
    }
    if matches!(around, Around::Configured) {
        write(".cargo/config.toml", "[build]\ntarget-dir = \"out\"\n");
        write("repository/.cargo/config.toml", "[build]\n");
    }
    if matches!(around, Around::BothConfigs) {
        write(
            "repository/.cargo/config",
            "[build]\ntarget-dir = \"legacy_out\"\n",
        );
        write(
            "repository/.cargo/config.toml",
            "[build]\ntarget-dir = \"modern_out\"\n",
        );
    }
    let contract = ryo_language::LinkedProject::new(project(), crate::fixtures::contract::QuietKit);
    let search_scope = ryo_language::ProjectSearchScope::default();
    let given_inventory = ryo_language::GivenProjectInventory::default();
    let observed_entries = ryo_language::ObservedEntries::default();
    let root = RootPath::from(
        above
            .path()
            .join("repository")
            .to_string_lossy()
            .into_owned(),
    );
    let manifests = [manifest("Cargo.toml", workspace)];
    let files = [ryo_language::FilePath::from("Cargo.toml".to_owned())];
    let wanted = [ryo_language::Relation::WorkspaceMember];
    let resolved = read_project(
        &contract,
        &ryo_language::ProjectRequest {
            search_scope: &search_scope,
            given_inventory: &given_inventory,
            observed_entries: &observed_entries,
            repository: ryo_language::Repository::Disk,
            root: &root,
            manifests: &manifests,
            notes: &[],
            files: &files,
            wanted: &wanted,
        },
        &mut ryo_language::Symbols::default(),
        &mut Collect::default(),
    )?;
    if matches!(around, Around::MissingMember) {
        assert!(
            !resolved.refused.is_empty(),
            "missing member manifest must refuse the workspace"
        );
    }
    let near: Vec<&'static str> = resolved
        .consulted
        .iter()
        .filter(|each| !each.path.as_ref().starts_with("../../"))
        .map(|each| {
            let tag = match each.state {
                ProjectDependencyState::Present(_) => "present",
                ProjectDependencyState::Missing => "missing",
            };
            &*Box::leak(format!("{}:{tag}", each.path.as_ref()).into_boxed_str())
        })
        .collect();
    Ok(Box::leak(near.into_boxed_slice()))
}

/// A directory holding a workspace whose one member is `member`.
pub(crate) fn workspace_with(member: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap_or_else(|err| panic!("tempdir failed: {err}"));
    if let Err(err) = std::fs::write(
        root.path().join("Cargo.toml"),
        format!("[workspace]\nmembers = [\"{member}\"]\n"),
    ) {
        panic!("write workspace manifest failed: {err}");
    }
    if let Err(err) = std::fs::create_dir_all(root.path().join(member)) {
        panic!("create member dir failed: {err}");
    }
    if let Err(err) = std::fs::write(
        root.path().join(member).join("Cargo.toml"),
        format!("[package]\nname = \"{member}\"\n"),
    ) {
        panic!("write member manifest failed: {err}");
    }
    root
}

/// What one contract, built once with the ports it calls, writes for `workspace_member` of the repository at `root`.
pub(crate) fn members_at<P>(contract: &P, root: &std::path::Path, member: &str) -> Reading
where
    P: ryo_language::ProjectEngine,
{
    let (mut out, mut symbols) = (Collect::default(), ryo_language::Symbols::default());
    let manifest_text = std::fs::read_to_string(root.join("Cargo.toml"))
        .unwrap_or_else(|err| panic!("read Cargo.toml failed: {err}"));
    let search_scope = ryo_language::ProjectSearchScope::default();
    let given_inventory = ryo_language::GivenProjectInventory::default();
    let observed_entries = ryo_language::ObservedEntries::default();
    let root_path = RootPath::from(root.to_string_lossy().into_owned());
    let manifests = [manifest("Cargo.toml", &manifest_text)];
    let files = [
        ryo_language::FilePath::from("Cargo.toml".to_owned()),
        ryo_language::FilePath::from(format!("{member}/Cargo.toml")),
    ];
    let wanted = [ryo_language::Relation::WorkspaceMember];
    let resolved = read_project(
        contract,
        &ryo_language::ProjectRequest {
            search_scope: &search_scope,
            given_inventory: &given_inventory,
            observed_entries: &observed_entries,
            repository: ryo_language::Repository::Disk,
            root: &root_path,
            manifests: &manifests,
            notes: &[],
            files: &files,
            wanted: &wanted,
        },
        &mut symbols,
        &mut out,
    )
    .unwrap_or_else(|err| panic!("the project is read: {err}"));
    let shown = format!("{member}/Cargo.toml");
    let numbered: Vec<&str> = ["Cargo.toml", shown.as_str()]
        .into_iter()
        .chain(resolved.unlisted.iter().map(AsRef::<str>::as_ref))
        .collect();
    written(
        &out,
        &symbols,
        (&numbered, b""),
        (
            ryo_language::SourcePath::from(SHOWN),
            ryo_language::Relation::WorkspaceMember,
        ),
        &[],
    )
}

#[test]
fn succeeds() {
    run(CONSULTED, Word::Succeeds, consulted);
}
