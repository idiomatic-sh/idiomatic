//! Package manifest shape validation, dependency precedence and workspace forms.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort as _;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::DependencyKind;
use ryo_language::Optionality;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;

type Input = (&'static str, &'static str);
/// Members, requirements, references, and where each requirement says its package comes from.
type Value = (usize, usize, usize, &'static str);
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("workspace_array_selects_packages"),
        word: Word::Succeeds,
        input: || ("package.json", r#"{"workspaces":["packages/*"]}"#),
        expect: Expect::Value((1, 0, 0, "")),
    },
    Case {
        name: CaseName("optional_dependency_overrides_normal"),
        word: Word::Succeeds,
        input: || {
            (
                "package.json",
                r#"{"dependencies":{"core":"*"},"optionalDependencies":{"core":"*"}}"#,
            )
        },
        expect: Expect::Value((0, 1, 0, "Registry")),
    },
    Case {
        name: CaseName("each_dependency_says_its_registry_its_path_its_git_repository_or_its_url"),
        word: Word::Succeeds,
        input: || {
            (
                "packages/app/package.json",
                r#"{"dependencies":{"a":"^1","b":"file:../b","c":"github:owner/c","d":"workspace:*","e":"https://example.com/e.tgz","f":"owner/f#main","g":"npm:other@2","h":"../h"}}"#,
            )
        },
        expect: Expect::Value((0, 8, 0, "Registry Path Git Workspace Url Git Registry Path")),
    },
    Case {
        name: CaseName("package_json_rejects_comments"),
        word: Word::Refuses,
        input: || ("package.json", "{ // comment\n}"),
        expect: Expect::Error(()),
    },
    Case {
        name: CaseName("dependency_versions_must_be_strings"),
        word: Word::Refuses,
        input: || ("package.json", r#"{"dependencies":{"x":42}}"#),
        expect: Expect::Error(()),
    },
];
fn subject((path, text): Input) -> Result<Value, Failure> {
    let declared = super::super::factory::new(
        QuietKit,
        crate::fixtures::contracts::packages(),
        crate::fixtures::contracts::catalogs(),
        crate::domain::requirements::factory::new(QuietKit, crate::fixtures::contracts::packages()),
    )
    .declared(ManifestRequest {
        manifest: &ManifestFile {
            path: FilePath::from(path.to_owned()),
            text: ManifestText::from(text.to_owned()),
        },
        candidates: &[FilePath::from("packages/core/package.json".to_owned())],
    })
    .map_err(|error| match error {
        ManifestReadingError::Unreadable(_message) => (),
    })?;
    if path == "package.json" && !declared.requirements.is_empty() {
        assert_eq!(declared.requirements[0].kind, DependencyKind::Normal);
        assert_eq!(declared.requirements[0].optional, Optionality::Optional);
    }
    let origins = declared
        .requirements
        .iter()
        .map(|requirement| format!("{:?}", requirement.origin))
        .collect::<Vec<_>>()
        .join(" ");
    Ok((
        declared.members.len(),
        declared.requirements.len(),
        declared.references.len(),
        &*Box::leak(origins.into_boxed_str()),
    ))
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
