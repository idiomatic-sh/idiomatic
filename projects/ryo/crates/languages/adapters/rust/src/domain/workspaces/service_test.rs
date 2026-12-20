//! The `workspaces` service's cases, over repositories held in memory and read by the real manifest and matching adapters.
use super::errors::WorkspacesError;
use super::fixtures;
use super::fixtures::{Files, PATH_MEMBER};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Matched, Word};
use crate::domain::paths::types::{RepoPath, Section};
use crate::domain::workspaces::interface::WorkspacesServicePort;
use crate::domain::workspaces::types::{Exclusion, WorkspaceRoot};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::project::{NoDeclarations, RestrictedPaths};
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;

/// What a row of the cases asks of a repository.
#[derive(Clone, Copy)]
enum Scenario {
    /// Keep only Cargo manifest paths among mixed inputs.
    Candidates,
    /// Swapping the declaration reader changes the transitive membership.
    Restricted,
    /// The workspace of a package below a workspace's directory.
    RootOfMember,
    /// The workspace a package says it is in.
    RootOfNamed,
    /// The workspace of a package no workspace is above.
    RootOfNone,
    /// The members of a workspace named by a pattern, one of them left out.
    Members,
    /// The members of a workspace one of whose members has no manifest.
    MissingMember,
    /// Whether a directory is left out by a workspace that names a member in it.
    ExcludedButNamed,
    /// The members of a workspace whose manifest is not there.
    MissingRoot,
    /// The members of a workspace declaring an invalid glob pattern.
    InvalidPattern,
}

/// What a row of the cases asks.
type Input = Scenario;
/// The answer, shown.
type Value = &'static str;
type Failure = WorkspacesError;

const FILES: Files = &[
    (
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/old\"]\n",
    ),
    ("crates/a/Cargo.toml", "[package]\nname = \"a\"\n"),
    ("crates/b/Cargo.toml", "[package]\nname = \"b\"\n"),
    ("crates/old/Cargo.toml", "[package]\nname = \"old\"\n"),
    (
        "elsewhere/Cargo.toml",
        "[package]\nname = \"e\"\nworkspace = \"..\"\n",
    ),
    ("lonely/Cargo.toml", "[workspace]\nmembers = [\"gone\"]\n"),
    (
        "badglob/Cargo.toml",
        "[workspace]\nmembers = [\"crates/[x\"]\n",
    ),
];

fn subject(scenario: Input) -> Result<Value, Failure> {
    fn shown(text: impl Into<Box<str>>) -> &'static str {
        Box::leak(text.into())
    }
    let path = |text: &str| RepoPath(text.into());
    let members = |manifest: &str| {
        fixtures::answering(FILES, |looking| {
            crate::factory::workspaces(QuietKit).members_of(looking, &path(manifest))
        })
        .map(|found| {
            shown(
                found
                    .members
                    .into_iter()
                    .map(|member| member.0)
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        })
    };
    match scenario {
        Scenario::Restricted => restricted_members(),
        Scenario::Candidates => {
            let inputs = [
                "b/Cargo.toml",
                "other/NotCargo.toml",
                "a/Cargo.toml",
                "Cargo.lock",
            ]
            .map(|name| ManifestFile {
                path: FilePath::from(name.to_owned()),
                text: ManifestText::from(String::new()),
            });
            let candidates = crate::factory::workspaces(QuietKit).candidates(&inputs);
            Ok(
                if *candidates == [path("b/Cargo.toml"), path("a/Cargo.toml")] {
                    "ordered"
                } else {
                    "wrong candidates"
                },
            )
        }
        Scenario::RootOfMember => Ok(shown(
            match fixtures::answering(FILES, |looking| {
                crate::factory::workspaces(QuietKit).root_of(looking, &path("crates/a/Cargo.toml"))
            }) {
                WorkspaceRoot::Found(root) => root.0,
                WorkspaceRoot::Absent => Box::default(),
            },
        )),
        Scenario::RootOfNamed => Ok(shown(
            match fixtures::answering(FILES, |looking| {
                crate::factory::workspaces(QuietKit).root_of(looking, &path("elsewhere/Cargo.toml"))
            }) {
                WorkspaceRoot::Found(root) => root.0,
                WorkspaceRoot::Absent => Box::default(),
            },
        )),
        Scenario::RootOfNone => Ok(shown(
            match fixtures::answering(FILES, |looking| {
                crate::factory::workspaces(QuietKit)
                    .root_of(looking, &path("crates/old/Cargo.toml"))
            }) {
                WorkspaceRoot::Found(root) => root.0,
                WorkspaceRoot::Absent => "none".into(),
            },
        )),
        Scenario::Members => members("Cargo.toml"),
        Scenario::MissingMember => members("lonely/Cargo.toml"),
        Scenario::MissingRoot => members("nowhere/Cargo.toml"),
        Scenario::InvalidPattern => members("badglob/Cargo.toml"),
        Scenario::ExcludedButNamed => {
            let root = fixtures::answering(FILES, |looking| {
                crate::factory::workspaces(QuietKit).load(looking, &path("lonely/Cargo.toml"))
            })
            .unwrap_or_default();
            Ok(match root.workspace {
                Section::Present(workspace)
                    if crate::factory::workspaces(QuietKit).excluded(
                        &workspace,
                        &path("lonely"),
                        &path("lonely/gone"),
                    ) == Exclusion::Excluded =>
                {
                    "excluded"
                }
                Section::Absent | Section::Present(_) => "kept",
            })
        }
    }
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("workspace_uses_the_selected_paths_and_declaration_reader"),
        word: Word::Succeeds,
        input: || Scenario::Restricted,
        expect: Expect::Value("app/Cargo.toml"),
    },
    Case {
        name: CaseName("workspace_candidates_keep_only_cargo_manifests_in_supply_order"),
        word: Word::Succeeds,
        input: || Scenario::Candidates,
        expect: Expect::Value("ordered"),
    },
    Case {
        name: CaseName("a_package_below_a_workspace_is_in_the_nearest_one"),
        word: Word::Succeeds,
        input: || Scenario::RootOfMember,
        expect: Expect::Value("Cargo.toml"),
    },
    Case {
        name: CaseName("a_package_is_in_the_workspace_it_says_it_is_in"),
        word: Word::Succeeds,
        input: || Scenario::RootOfNamed,
        expect: Expect::Value("Cargo.toml"),
    },
    Case {
        name: CaseName(
            "a_package_with_a_workspace_above_it_is_in_that_one_whether_or_not_it_leaves_it_out",
        ),
        word: Word::Succeeds,
        input: || Scenario::RootOfNone,
        expect: Expect::Value("Cargo.toml"),
    },
    Case {
        name: CaseName("members_named_by_a_pattern_are_found_and_an_excluded_one_is_left_out"),
        word: Word::Succeeds,
        input: || Scenario::Members,
        expect: Expect::Value("crates/a/Cargo.toml crates/b/Cargo.toml"),
    },
    Case {
        name: CaseName("a_directory_a_workspace_names_as_a_member_is_not_left_out"),
        word: Word::Succeeds,
        input: || Scenario::ExcludedButNamed,
        expect: Expect::Value("kept"),
    },
    Case {
        name: CaseName("a_member_that_cannot_be_read_refuses_the_workspace"),
        word: Word::Refuses,
        input: || Scenario::MissingMember,
        expect: Expect::Refusal(|error| {
            cases::selects(Matched(
                matches!(error, WorkspacesError::Member { manifest, reason }
                if &*manifest.0 == "lonely/gone/Cargo.toml" && &*reason.0 == "lonely/gone/Cargo.toml"),
            ))
        }),
    },
    Case {
        name: CaseName("a_workspace_whose_manifest_cannot_be_read_is_refused"),
        word: Word::Refuses,
        input: || Scenario::MissingRoot,
        expect: Expect::Refusal(|error| {
            cases::selects(Matched(
                matches!(error, WorkspacesError::Unreadable { manifest, reason }
                if &*manifest.0 == "nowhere/Cargo.toml" && &*reason.0 == "nowhere/Cargo.toml"),
            ))
        }),
    },
    Case {
        name: CaseName("an_invalid_member_glob_pattern_refuses_the_workspace"),
        word: Word::Refuses,
        input: || Scenario::InvalidPattern,
        expect: Expect::Refusal(|error| {
            cases::selects(Matched(
                matches!(error, WorkspacesError::Pattern { manifest, pattern, reason }
                if &*manifest.0 == "badglob/Cargo.toml" && &*pattern.0 == "crates/[x" && !reason.is_empty()),
            ))
        }),
    },
];

fn check(service: &impl WorkspacesServicePort) {
    assert_eq!(service.candidates(&[]).len(), 0);
}

#[test]
fn succeeds() {
    let service = crate::factory::workspaces(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, subject);
    let discovered = fixtures::answering(FILES, |looking| {
        crate::factory::workspaces(QuietKit).members_of(looking, &RepoPath("Cargo.toml".into()))
    })
    .expect("readable workspace");
    assert!(
        matches!(&discovered.root.workspace,Section::Present(workspace) if workspace.members.len()==1 && workspace.exclude.len()==1)
    );
    assert_eq!(discovered.members.len(), 2);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

/// Check both selectors on real workspace manifests.
fn restricted_members() -> Result<Value, Failure> {
    let path = |text: &str| RepoPath(text.into());
    let restricted = crate::domain::workspaces::factory::new(
        RestrictedPaths(crate::domain::paths::factory::new(QuietKit)),
        crate::factory::declarations(QuietKit),
        QuietKit,
    );
    assert_eq!(
        fixtures::answering(FILES, |looking| {
            restricted.root_of(looking, &path("elsewhere/Cargo.toml"))
        }),
        WorkspaceRoot::Absent
    );
    let root = path("Cargo.toml");
    let standard = fixtures::answering(PATH_MEMBER, |looking| {
        crate::factory::workspaces(QuietKit).members_of(looking, &root)
    })?;
    assert!(standard.members.contains(&path("helper/Cargo.toml")));
    let reader = crate::domain::workspaces::factory::new(
        crate::domain::paths::factory::new(QuietKit),
        NoDeclarations,
        QuietKit,
    );
    let found = fixtures::answering(PATH_MEMBER, |looking| reader.members_of(looking, &root))?;
    Ok(Box::leak(
        found
            .members
            .into_iter()
            .map(|member| member.0)
            .collect::<Vec<_>>()
            .join(" ")
            .into_boxed_str(),
    ))
}
