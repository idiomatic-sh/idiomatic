//! What the `add` use case promises, against the fakes of the ports it calls.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::errors::AddError;
use super::interface::AddUseCase as _;
use super::types::{AddRequest, DefinitionAsked};
use super::use_case::AddUseCaseImpl;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::inbound::use_cases::check::fixtures::{Workspace, package, repository_of, selection};
use crate::outbound::manifest::errors::ManifestError;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::manifest::types::{DefinitionText, EntryDraft};
use crate::outbound::repository::interface::RepositoryPort as _;
use tastemaker_values::domain::definitions::types::{
    Definition, RuleFile, SpecFile, TemplateFile, WorkspaceFile,
};
use tastemaker_values::domain::entries::types::{Value as ParamValue, ValueText, ValueWriter};
use tastemaker_values::domain::files::types::{FileText, MachinePath};
use tastemaker_values::domain::packages::types::{DefinitionKind, Lock, PackageManifest};
use tastemaker_values::domain::paths::types::RepoPath;
use tastemaker_values::domain::scenario_files::types::{ScenarioRoot, Wrapper};
use tastemaker_values::domain::writing::types::Writing;

/// The workspace file, the definition asked for, and where.
type Input = (Workspace, &'static str, &'static str, Writing, Problem);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    None,
    MissingDependency,
    LockWrite,
    /// The same definition added at the same place twice.
    AddedTwice,
    /// Lock serialization fails before writing the manifest or lock.
    LockSerialize,
}
/// What the entry is, as `package/name@version`.
type Value = String;
type Failure = AddError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_dry_run_preserves_manifest_and_lock"),
        word: Word::Succeeds,
        input: || {
            (
                Workspace::Placed,
                "part",
                "src/c",
                Writing::DryRun,
                Problem::None,
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_escaping_at_path_is_refused"),
        word: Word::Refuses,
        input: || {
            (
                Workspace::Placed,
                "p/marker",
                "../../etc/passwd",
                Writing::Write,
                Problem::None,
            )
        },
        expect: Expect::Refusal(|error| selection(matches!(error, AddError::InvalidPath { .. }))),
    },
    Case {
        name: CaseName("unresolved_transitive_assets_refuse_before_writes"),
        word: Word::Refuses,
        input: || {
            (
                Workspace::Placed,
                "part",
                "src/c",
                Writing::Write,
                Problem::MissingDependency,
            )
        },
        expect: Expect::Refusal(|error| selection(matches!(error, AddError::Resolution { .. }))),
    },
    Case {
        name: CaseName("lock_serialize_failure_preserves_manifest_and_lock"),
        word: Word::Fails,
        input: || {
            (
                Workspace::Placed,
                "part",
                "src/c",
                Writing::Write,
                Problem::LockSerialize,
            )
        },
        expect: Expect::Refusal(|error| {
            selection(matches!(
                error,
                AddError::Manifest {
                    source: ManifestError::Serialize { .. },
                    ..
                }
            ))
        }),
    },
    Case {
        name: CaseName("lock_write_failure_reports_partial_state"),
        word: Word::Fails,
        input: || {
            (
                Workspace::Placed,
                "part",
                "src/c",
                Writing::Write,
                Problem::LockWrite,
            )
        },
        expect: Expect::Refusal(|error| selection(matches!(error, AddError::Relock { .. }))),
    },
    Case {
        name: CaseName("a_spec_is_added_at_its_latest_version"),
        word: Word::Succeeds,
        input: || {
            (
                Workspace::Placed,
                "part",
                "src/c",
                Writing::Write,
                Problem::None,
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_rule_added_at_the_workspace_reaches_it_through_dot"),
        word: Word::Succeeds,
        input: || {
            (
                Workspace::Placed,
                "p/marker",
                ".",
                Writing::Write,
                Problem::None,
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_package_qualified_rule_is_added"),
        word: Word::Succeeds,
        input: || {
            (
                Workspace::Placed,
                "p/marker",
                "src",
                Writing::Write,
                Problem::None,
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_spec_added_at_a_capture_writes_no_count"),
        word: Word::Succeeds,
        input: || {
            (
                Workspace::Placed,
                "part",
                "src/{name}",
                Writing::Write,
                Problem::None,
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("adding_the_same_entry_twice_writes_it_once"),
        word: Word::Succeeds,
        input: || {
            (
                Workspace::Placed,
                "part",
                "src/c",
                Writing::Write,
                Problem::AddedTwice,
            )
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_definition_no_package_holds_is_refused"),
        word: Word::Refuses,
        input: || {
            (
                Workspace::Placed,
                "absent",
                "src",
                Writing::Write,
                Problem::None,
            )
        },
        expect: Expect::Refusal(|actual| {
            if actual
                == &(AddError::NoDefinition {
                    definition: "absent".into(),
                })
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_workspace_file_the_manifest_cannot_read_fails_the_add"),
        word: Word::Fails,
        input: || {
            (
                Workspace::Broken,
                "part",
                "src/c",
                Writing::Write,
                Problem::None,
            )
        },
        expect: Expect::Refusal(|error| selection(matches!(error, AddError::Manifest { .. }))),
    },
];

fn subject((workspace, definition, at, writing, problem): Input) -> Result<Value, Failure> {
    let mut repository = repository_of(workspace);
    if problem == Problem::LockWrite {
        let _: bool = repository
            .write_failures
            .insert(RepoPath("tastemaker.lock".into()));
    }
    let files = Arc::new(repository);
    let before = files.files.lock().expect("files").clone();
    let mut package = package();
    if problem == Problem::MissingDependency {
        drop(package.files.insert(
            ("/p".into(), "specs/part/0.1.0/spec.toml".into()),
            crate::inbound::use_cases::check::fixtures::SPEC
                .replacen(
                    "\n[[scenarios]]",
                    "\nrules=[{rule=\"absent/missing@0.1.0\",include=[\"**\"]}]\n\n[[scenarios]]",
                    1,
                )
                .into(),
        ));
    }
    let manifest: Arc<dyn ManifestPort> = if problem == Problem::LockSerialize {
        Arc::new(FailingLockManifest(
            crate::outbound::manifest::factory::toml(),
        ))
    } else {
        Arc::new(crate::outbound::manifest::factory::toml())
    };
    let add = AddUseCaseImpl::new(
        Arc::<crate::outbound::repository::fixtures::fake::RepositoryFake>::clone(&files),
        manifest,
        Arc::new(package),
        Arc::new(crate::outbound::matching::factory::globset()),
    );
    let request = AddRequest {
        start: MachinePath("/fake".into()),
        definition: DefinitionAsked(definition.into()),
        at: RepoPath(at.into()),
        params: BTreeMap::new(),
        writing,
    };
    if problem == Problem::AddedTwice {
        let _first = add.add(request.clone())?;
    }
    let result = add.add(request);
    let after = files.files.lock().expect("files").clone();
    if matches!(result, Err(AddError::Relock { .. })) {
        assert_ne!(
            before[&RepoPath("tastemaker.toml".into())],
            after[&RepoPath("tastemaker.toml".into())]
        );
        assert!(!after.contains_key(&RepoPath("tastemaker.lock".into())));
    } else if result.is_err() || writing == Writing::DryRun {
        assert_eq!(before, after);
    } else {
        // A write that succeeded changes the files; the checks below read what it wrote.
    }
    let report = result?;
    if writing == Writing::Write {
        let text = &after[&RepoPath("tastemaker.lock".into())];
        assert!(
            text.0.contains("marker") && text.0.contains("part"),
            "all existing and added releases are locked"
        );
    } else {
        return Ok(String::new());
    }

    // The entry is written once, and with no `count`: the path says how many it places.
    let written = files
        .open(&MachinePath("/fake".into()))
        .read(&RepoPath("tastemaker.toml".into()))
        .is_ok_and(|text| {
            text.0.matches(&format!("\"{at}\"")).count() == 1
                && !text.0.contains("count")
                && !text.0.contains("include = [\"\"]")
        });
    let expected = if definition == "part" {
        "p/part@0.1.0"
    } else {
        "p/marker@0.1.0"
    };
    Ok(if &*report.entry.0 == expected && written {
        String::new()
    } else {
        format!("{} written {written}", report.entry.0)
    })
}

/// Wraps a real manifest port but refuses `lock_text` with `ManifestError::Serialize`.
struct FailingLockManifest<M>(M);

impl<M: ValueWriter> ValueWriter for FailingLockManifest<M> {
    fn write(&self, value: &ParamValue) -> ValueText {
        self.0.write(value)
    }
}

impl<M: ManifestPort> ManifestPort for FailingLockManifest<M> {
    fn workspace_file(&self, text: &DefinitionText) -> Result<WorkspaceFile, ManifestError> {
        self.0.workspace_file(text)
    }
    fn spec(&self, text: &DefinitionText) -> Result<SpecFile, ManifestError> {
        self.0.spec(text)
    }
    fn rule(&self, text: &DefinitionText) -> Result<RuleFile, ManifestError> {
        self.0.rule(text)
    }
    fn template(&self, text: &DefinitionText) -> Result<TemplateFile, ManifestError> {
        self.0.template(text)
    }
    fn definition(
        &self,
        kind: DefinitionKind,
        text: &DefinitionText,
    ) -> Result<Definition, ManifestError> {
        self.0.definition(kind, text)
    }
    fn package(&self, text: &DefinitionText) -> Result<PackageManifest, ManifestError> {
        self.0.package(text)
    }
    fn lock(&self, text: &DefinitionText) -> Result<Lock, ManifestError> {
        self.0.lock(text)
    }
    fn lock_text(&self, _lock: &Lock) -> Result<DefinitionText, ManifestError> {
        Err(ManifestError::Serialize {
            reason: "injected lock serialization failure".to_owned(),
        })
    }
    fn add_entry(&self, file: &FileText, entry: &EntryDraft) -> Result<FileText, ManifestError> {
        self.0.add_entry(file, entry)
    }
    fn rebased(&self, file: &FileText, here: &RepoPath) -> Result<FileText, ManifestError> {
        self.0.rebased(file, here)
    }
    fn scenario_root(&self, root: &ScenarioRoot<'_>) -> DefinitionText {
        self.0.scenario_root(root)
    }
    fn scenario_wrapper(&self, wrapper: &Wrapper<'_>) -> DefinitionText {
        self.0.scenario_wrapper(wrapper)
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    run(CASES, Word::Fails, subject);
}
