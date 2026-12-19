//! What the `project` contract promises: the manifests of a repository become the rows of
//! `package_dependency` and `workspace_member`, from what the files hold; no manifest, no rows;
//! a manifest that cannot be read is refused and gives no row.
use super::fixtures;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Matched, Word};
use crate::domain::link_state::interface::LinkStateServicePort as LinkState;
use crate::domain::packages::types::{Located, Packages};
use crate::domain::paths::types::RepoPath;
use crate::fixtures::contract::{Collect, Reading};
use crate::fixtures::project::{
    A_ALONE, A_DEPENDS_ON_B, A_DEPENDS_ON_PATCHED_B, REFUSED, TWO_MEMBERS, Wrote,
};
use crate::fixtures::reading::SHOWN;
use crate::fixtures::{contract, project};
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::Relation;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;
use std::collections::BTreeSet;

/// What a row gives the contract: what its port would report, and the manifests of the repository.
#[derive(Clone, Copy)]
enum Given {
    /// A repository with no manifest.
    Nothing,
    /// A workspace of two members, one depending on the other.
    Workspace,
    /// A workspace of two members, one depending on the other by a version the workspace's `[patch]` puts in its directory.
    Patched,
    /// A manifest that cannot be read.
    Refused,
    /// Manifests of another language only.
    OtherManifests,
    /// A workspace of one package whose files link to one another, and the relations that say so are asked for.
    Linked,
    /// The same, and they are not asked for.
    LinkedButNotAsked,
    /// The same, asked for, with bytes that hold no note in place of the notes of one file.
    LinkedFromAnUnreadableNote,
    /// Linking cannot assign a source note to a missing file slot.
    TruncatedNotes,
    /// Linking uses binary search on file identifiers.
    UnorderedPaths,
    /// A manifest the run supplies that is not on disk.
    SuppliedNotOnDisk,
    /// A manifest the run supplies whose text differs from the one on disk, which cannot be read.
    SuppliedDiffersFromDisk,
    /// One contract, built once, serving the repositories of two roots.
    TwoRoots,
    /// A workspace with an invalid member glob pattern (`crates/[x`) is refused instead of silently matching nothing.
    InvalidWorkspaceGlob,
    /// An unparsable `.cargo/config.toml` on disk is surfaced in `resolved.refused`.
    UnparsableCargoConfig,
    /// Legacy config in the parent sets the output directory and shadows malformed modern config.
    ParentTargetDirectory,
}

/// What a row of the cases is given.
type Input = Given;
/// What the contract wrote, relation by relation, for the relations asked of it.
type Value = &'static [Wrote];
/// Project error type.
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("language_without_manifests_gives_an_empty_report"),
        word: Word::Succeeds,
        input: || Given::Nothing,
        expect: Expect::Value(&[
            project::nothing(Relation::PackageDependency),
            project::nothing(Relation::WorkspaceMember),
        ]),
    },
    Case {
        name: CaseName("manifests_of_another_language_are_not_asked_about"),
        word: Word::Succeeds,
        input: || Given::OtherManifests,
        expect: Expect::Value(&[
            project::nothing(Relation::PackageDependency),
            project::nothing(Relation::WorkspaceMember),
        ]),
    },
    Case {
        name: CaseName("a_workspace_gives_a_row_for_each_member_and_each_dependency"),
        word: Word::Succeeds,
        input: || Given::Workspace,
        expect: Expect::Value(&[A_DEPENDS_ON_B, TWO_MEMBERS]),
    },
    Case {
        name: CaseName("a_dependency_by_version_the_workspace_patches_to_a_member_is_a_row"),
        word: Word::Succeeds,
        input: || Given::Patched,
        expect: Expect::Value(&[A_DEPENDS_ON_PATCHED_B, TWO_MEMBERS]),
    },
    Case {
        name: CaseName(
            "the_files_of_a_package_that_link_give_a_dependency_and_a_row_for_each_file_examined",
        ),
        word: Word::Succeeds,
        input: || Given::Linked,
        expect: Expect::Value(&[
            A_DEPENDS_ON_B,
            TWO_MEMBERS,
            Wrote {
                relation: Relation::SourceDependency,
                reading: Reading {
                    rows: &[&[
                        contract::want_file("a/src/b.rs"),
                        contract::want_file("a/src/c.rs"),
                        contract::want_span((1, 5), (1, 21)),
                        contract::want_name("crate::c::thing"),
                    ]],
                    causes: &[],
                },
            },
            Wrote {
                relation: Relation::AnalyzedSource,
                reading: Reading {
                    rows: &[
                        &[contract::want_file("a/src/b.rs")],
                        &[contract::want_file("a/src/c.rs")],
                        &[contract::want_file("a/src/lib.rs")],
                    ],
                    causes: &[],
                },
            },
        ]),
    },
    Case {
        name: CaseName("out_of_order_paths_cannot_silently_drop_a_link"),
        word: Word::Refuses,
        input: || Given::UnorderedPaths,
        expect: Expect::Refusal(|error| {
            cases::selects(Matched(
                matches!(error, ProjectError::Context { reason } if reason.as_ref() == "project file paths must be strictly ordered"),
            ))
        }),
    },
    Case {
        name: CaseName("a_missing_note_slot_cannot_silently_drop_a_link"),
        word: Word::Refuses,
        input: || Given::TruncatedNotes,
        expect: Expect::Refusal(|error| {
            cases::selects(Matched(
                matches!(error, ProjectError::Context { reason } if reason.as_ref() == "linking requires a note slot for each project file"),
            ))
        }),
    },
    Case {
        name: CaseName("bytes_that_hold_no_note_refuse_the_links_and_lose_no_file_without_a_word"),
        word: Word::Refuses,
        input: || Given::LinkedFromAnUnreadableNote,
        expect: Expect::Refusal(|error| {
            cases::selects(Matched(matches!(error, ProjectError::Context { .. })))
        }),
    },
    Case {
        name: CaseName("the_files_are_not_read_when_no_relation_that_links_them_is_asked_for"),
        word: Word::Succeeds,
        input: || Given::LinkedButNotAsked,
        expect: Expect::Value(&[A_DEPENDS_ON_B, TWO_MEMBERS]),
    },
    Case {
        name: CaseName("a_manifest_the_run_supplies_is_read_though_it_is_not_on_disk"),
        word: Word::Succeeds,
        input: || Given::SuppliedNotOnDisk,
        expect: Expect::Value(&[project::nothing(Relation::PackageDependency), A_ALONE]),
    },
    Case {
        name: CaseName("the_text_the_run_supplies_is_read_in_place_of_the_text_on_disk"),
        word: Word::Succeeds,
        input: || Given::SuppliedDiffersFromDisk,
        expect: Expect::Value(&[project::nothing(Relation::PackageDependency), A_ALONE]),
    },
    Case {
        name: CaseName("one_contract_serves_the_repositories_of_two_roots"),
        word: Word::Succeeds,
        input: || Given::TwoRoots,
        expect: Expect::Value(&[
            Wrote {
                relation: Relation::WorkspaceMember,
                reading: Reading {
                    rows: &[&[
                        contract::want_file("Cargo.toml"),
                        contract::want_file("m/Cargo.toml"),
                    ]],
                    causes: &[],
                },
            },
            Wrote {
                relation: Relation::WorkspaceMember,
                reading: Reading {
                    rows: &[&[
                        contract::want_file("Cargo.toml"),
                        contract::want_file("n/Cargo.toml"),
                    ]],
                    causes: &[],
                },
            },
        ]),
    },
    Case {
        name: CaseName("a_manifest_that_cannot_be_read_is_refused_and_gives_no_row"),
        word: Word::Succeeds,
        input: || Given::Refused,
        expect: Expect::Value(REFUSED),
    },
    Case {
        name: CaseName("an_invalid_workspace_glob_is_refused_with_a_diagnostic"),
        word: Word::Succeeds,
        input: || Given::InvalidWorkspaceGlob,
        expect: Expect::Value(&[
            project::nothing(Relation::PackageDependency),
            project::nothing(Relation::WorkspaceMember),
        ]),
    },
    Case {
        name: CaseName("a_parent_cargo_config_places_outputs_relative_to_its_own_directory"),
        word: Word::Succeeds,
        input: || Given::ParentTargetDirectory,
        expect: Expect::Value(&[Wrote {
            relation: Relation::FilePackage,
            reading: Reading {
                rows: &[
                    &[
                        contract::want_file("a/Cargo.toml"),
                        contract::want_file("a/Cargo.toml"),
                    ],
                    &[
                        contract::want_file("a/src/lib.rs"),
                        contract::want_file("a/Cargo.toml"),
                    ],
                ],
                causes: &[],
            },
        }]),
    },
    Case {
        name: CaseName("an_unparsable_cargo_config_is_surfaced_as_refused"),
        word: Word::Succeeds,
        input: || Given::UnparsableCargoConfig,
        expect: Expect::Value(&[Wrote {
            relation: Relation::WorkspaceMember,
            reading: Reading {
                rows: &[&[
                    contract::want_file("a/Cargo.toml"),
                    contract::want_file("a/Cargo.toml"),
                ]],
                causes: &["`.cargo/config.toml` was refused: unclosed table, expected `]`"],
            },
        }]),
    },
];

/// Runs the unparsable `.cargo/config.toml` refusal scenario on disk.
fn unparsable_cargo_config() -> Result<Value, Failure> {
    let Ok(dir) = tempfile::tempdir() else {
        return Err(ProjectError::Context {
            reason: ToolMessage::from("tempdir failed".to_owned()),
        });
    };
    let root_path = dir.path();
    drop(std::fs::create_dir_all(root_path.join(".cargo")));
    drop(std::fs::create_dir_all(root_path.join("a")));
    let manifest_text = "[package]\nname = \"a\"\n";
    drop(std::fs::write(
        root_path.join("a/Cargo.toml"),
        manifest_text,
    ));
    drop(std::fs::write(
        root_path.join(".cargo/config.toml"),
        "[build\nbroken",
    ));
    let contract = project::linked_project(crate::fixtures::contracts::project());
    let (mut out, mut symbols) = (Collect::default(), Symbols::default());
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(root_path.to_string_lossy().into_owned());
    let manifests = [project::manifest("a/Cargo.toml", manifest_text)];
    let files = [FilePath::from("a/Cargo.toml".to_owned())];
    let wanted = [Relation::WorkspaceMember];
    let resolved = contract::read_project(
        &contract,
        &ProjectRequest {
            search_scope: &search_scope,
            given_inventory: &given_inventory,
            observed_entries: &observed_entries,
            repository: Repository::Disk,
            root: &root,
            manifests: &manifests,
            notes: &[],
            files: &files,
            wanted: &wanted,
        },
        &mut symbols,
        &mut out,
    )?;
    assert!(
        resolved
            .refused
            .iter()
            .any(|item| item.path.as_ref().ends_with(".cargo/config.toml")),
        "expected unparsable .cargo/config.toml to be reported in resolved.refused, got {:?}",
        resolved.refused
    );
    let numbered: Vec<&str> = ["a/Cargo.toml"]
        .into_iter()
        .chain(resolved.unlisted.iter().map(AsRef::<str>::as_ref))
        .collect();
    let wrote = vec![Wrote {
        relation: Relation::WorkspaceMember,
        reading: contract::written(
            &out,
            &symbols,
            (&numbered, b""),
            (SourcePath::from(SHOWN), Relation::WorkspaceMember),
            &[],
        ),
    }];
    Ok(Box::leak(wrote.into_boxed_slice()))
}

/// Inputs prepared for one contract scenario of `project`.
struct PreparedCase {
    /// Held repository files for the in-memory fixture adapter.
    held: Vec<(&'static str, &'static str)>,
    /// Manifests explicitly passed in `ProjectRequest.manifests`.
    manifests: Vec<ManifestFile>,
    /// File notes aligned with `files`.
    notes: Vec<Bytes>,
    /// File paths listed in `ProjectRequest.files`.
    files: Vec<FilePath>,
    /// Relations queried by the scenario.
    wanted: Vec<Relation>,
}

/// Change only the selected input of a linked project.
fn linked_case(given: Given, mut wanted: Vec<Relation>) -> PreparedCase {
    let (mut notes, mut files) = project::linked();
    if matches!(given, Given::LinkedFromAnUnreadableNote)
        && let Some(slot) = notes.get_mut(2)
    {
        *slot = Bytes::from(vec![0xFF]);
    }
    if matches!(given, Given::TruncatedNotes) {
        let _removed = notes.remove(2);
    }
    if matches!(given, Given::UnorderedPaths) {
        files.swap(2, 3);
        notes.swap(2, 3);
    }
    if matches!(given, Given::TruncatedNotes | Given::UnorderedPaths) {
        wanted = vec![Relation::SourceDependency];
    }
    if matches!(given, Given::Linked | Given::LinkedFromAnUnreadableNote) {
        wanted.extend([Relation::SourceDependency, Relation::AnalyzedSource]);
    }
    let held = project::workspace();
    let manifests = vec![project::held_manifest(&held, "a/Cargo.toml")];
    PreparedCase {
        held,
        manifests,
        notes,
        files,
        wanted,
    }
}

/// Builds the repository, manifest, note, file, and relation inputs for `given`.
fn prepare_case(given: Given) -> PreparedCase {
    let (notes, mut files) = (Vec::new(), Vec::new());
    let mut wanted = vec![Relation::PackageDependency, Relation::WorkspaceMember];
    let (held, manifests) = match given {
        Given::Linked
        | Given::LinkedButNotAsked
        | Given::LinkedFromAnUnreadableNote
        | Given::TruncatedNotes
        | Given::UnorderedPaths => {
            return linked_case(given, wanted);
        }
        Given::Nothing | Given::TwoRoots | Given::UnparsableCargoConfig => (Vec::new(), Vec::new()),
        Given::ParentTargetDirectory => {
            wanted = vec![Relation::FilePackage];
            files = ["a/Cargo.toml", "a/out/generated.rs", "a/src/lib.rs"]
                .map(|path| FilePath::from(path.to_owned()))
                .to_vec();
            (
                vec![
                    (".cargo/config", "[build]\ntarget-dir = \"a/out\"\n"),
                    (".cargo/config.toml", "[build\nbroken"),
                ],
                vec![project::manifest(
                    "a/Cargo.toml",
                    "[package]\nname = \"a\"\n",
                )],
            )
        }
        Given::InvalidWorkspaceGlob => {
            let bad_glob = vec![
                ("Cargo.toml", "[workspace]\nmembers = [\"crates/[x\"]\n"),
                ("crates/alpha/Cargo.toml", "[package]\nname = \"alpha\"\n"),
            ];
            let supplied = vec![project::held_manifest(&bad_glob, "Cargo.toml")];
            (bad_glob, supplied)
        }
        Given::OtherManifests => (
            project::workspace(),
            vec![
                project::manifest("package.json", "{}"),
                project::manifest("pyproject.toml", ""),
            ],
        ),
        Given::Workspace => (
            project::workspace(),
            ["Cargo.toml", "a/Cargo.toml", "b/Cargo.toml"]
                .map(|path| project::held_manifest(&project::workspace(), path))
                .to_vec(),
        ),
        Given::Patched => (
            project::patched(),
            ["Cargo.toml", "a/Cargo.toml", "b/Cargo.toml"]
                .map(|path| project::held_manifest(&project::patched(), path))
                .to_vec(),
        ),
        Given::Refused => {
            let broken = vec![("Cargo.toml", "[package\nbroken")];
            let supplied = vec![project::held_manifest(&broken, "Cargo.toml")];
            (broken, supplied)
        }
        Given::SuppliedNotOnDisk => (
            Vec::new(),
            vec![project::manifest(
                "a/Cargo.toml",
                "[package]\nname = \"a\"\n",
            )],
        ),
        Given::SuppliedDiffersFromDisk => (
            vec![("a/Cargo.toml", "[package\nbroken")],
            vec![project::manifest(
                "a/Cargo.toml",
                "[package]\nname = \"a\"\n",
            )],
        ),
    };
    if files.is_empty() {
        files = manifests.iter().map(|each| each.path.clone()).collect();
        files.sort();
    }
    PreparedCase {
        held,
        manifests,
        notes,
        files,
        wanted,
    }
}

/// Runs one `project` contract scenario.
fn subject(given: Input) -> Result<Value, Failure> {
    if matches!(given, Given::TwoRoots) {
        return Ok(fixtures::two_roots(
            NameText::from("m"),
            NameText::from("n"),
        ));
    }
    if matches!(given, Given::UnparsableCargoConfig) {
        return unparsable_cargo_config();
    }
    let prepared = prepare_case(given);
    if matches!(given, Given::Linked) {
        verify_project_demands(&prepared)?;
    }
    let contract = project::linked_project(project::use_case(prepared.held));
    let listed: Vec<String> = prepared
        .files
        .iter()
        .map(|each| each.as_ref().to_owned())
        .collect();
    let mut wrote = Vec::new();
    for relation in prepared.wanted {
        let (mut out, mut symbols) = (Collect::default(), Symbols::default());
        let resolved = project::with_request(
            &prepared.manifests,
            &prepared.notes,
            &prepared.files,
            relation,
            |req| contract::read_project(&contract, req, &mut symbols, &mut out),
        )?;
        if matches!(given, Given::InvalidWorkspaceGlob) {
            assert!(
                resolved
                    .refused
                    .iter()
                    .any(|item| item.reason.as_ref().contains("crates/[x")),
                "invalid workspace glob must be refused, got {:?}",
                resolved.refused
            );
            wrote.push(project::nothing(relation));
            continue;
        }
        let numbered: Vec<&str> = listed
            .iter()
            .map(String::as_str)
            .chain(resolved.unlisted.iter().map(AsRef::<str>::as_ref))
            .collect();
        wrote.push(Wrote {
            relation,
            reading: contract::written(
                &out,
                &symbols,
                (&numbered, &[b'x'; 32]),
                (SourcePath::from(SHOWN), relation),
                &[],
            ),
        });
    }
    Ok(Box::leak(wrote.into_boxed_slice()))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

/// Request listing alone and then both linking and placement on the same worker.
fn verify_project_demands(input: &PreparedCase) -> Result<(), Failure> {
    let project = project::use_case(input.held.clone());
    project::with_request(
        &input.manifests,
        &input.notes,
        &input.files,
        Relation::WorkspaceMember,
        |request| {
            let listing = project.resolve(request)?.derived;
            assert_eq!(listing.placement.len(), 0);
            assert_eq!(listing.analyzed.len(), 0);
            let listed = listing
                .located
                .expect("the workspace was read")
                .listed
                .expect("manifest numbering");
            assert!(!listed.is_empty());
            let alternate = project::use_case_with_listing(input.held.clone(), OffsetListing);
            let numbered = alternate
                .resolve(request)?
                .derived
                .located
                .expect("the workspace was read")
                .listed
                .expect("custom numbering");
            assert!(numbered.keys().eq(listed.keys()));
            assert_ne!(listed, numbered);
            assert_eq!(
                numbered.values().next().copied(),
                Some(FileId::from(9_000_u32))
            );
            let links = project
                .resolve(&ProjectRequest {
                    wanted: &[Relation::SourceDependency],
                    ..*request
                })?
                .derived;
            assert!(
                links
                    .located
                    .expect("the workspace was read")
                    .listed
                    .is_none()
            );
            assert_ne!(links.analyzed.len(), 0);
            assert_eq!(links.placement.len(), 0);
            let wanted = [
                Relation::SourceDependency,
                Relation::FilePackage,
                Relation::PackageDependency,
            ];
            let mixed = project
                .resolve(&ProjectRequest {
                    wanted: &wanted,
                    ..*request
                })?
                .derived;
            assert_ne!(mixed.placement.len(), 0);
            assert_ne!(mixed.analyzed.len(), 0);
            assert_eq!(
                mixed
                    .located
                    .expect("the workspace was read")
                    .listed
                    .expect("manifest numbering"),
                listed
            );
            Ok(())
        },
    )
}

/// Start manifest numbers outside the small fixture's inventory so the selected worker is observable.
struct OffsetListing;
impl LinkState for OffsetListing {
    fn located_of(&self, _: &[FilePath], names: BTreeSet<RepoPath>, packages: Packages) -> Located {
        let listed = names
            .into_iter()
            .zip((9_000_u32..).map(FileId::from))
            .collect();
        Located {
            packages,
            listed: Some(listed),
        }
    }
}
