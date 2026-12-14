//! The accepted and the refused inputs of the `toml` adapter's schemas.

use super::{ConfigSchema, ManifestSchema, ManifestSchemaError};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::types::Config;
use crate::domain::rust_targets::types::Replacement;
use crate::domain::rust_targets::types::{
    Inheritance, Manifest, PackageName, Platform, Revision, Version,
};

/// The shape a row converts.
#[derive(Clone, Copy)]
enum Scenario {
    /// A `Cargo.toml`.
    Manifest(&'static str),
    /// A workspace with platform-specific package dependencies.
    TargetDependencies(&'static str),
    /// A `.cargo/config.toml`.
    Configuration(&'static str),
}

/// What a row converts: the text of a manifest, or of a configuration.
type Input = Scenario;
/// The dependencies the manifest declares, one each as `key kind version path source origin`, or the directory the configuration names.
type Value = std::borrow::Cow<'static, str>;
type Failure = ManifestSchemaError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_package_with_two_tables_of_dependencies_gives_both"),
        word: Word::Succeeds,
        input: || {
            Scenario::Manifest(
                "[package]\nname = \"a\"\n[dependencies]\nx = \"1\"\n[dev-dependencies]\ny = { path = \"../y\" }\n",
            )
        },
        expect: Expect::Value(Value::Borrowed(
            "x Normal 1 - crates-io Registry; y Dev - ../y crates-io Path |",
        )),
    },
    Case {
        name: CaseName("a_dependency_says_its_registry_its_path_or_its_git_repository"),
        word: Word::Succeeds,
        input: || {
            Scenario::Manifest(
                "[package]\nname = \"a\"\n[dependencies]\nserde_json = \"1\"\nlocal = { path = \"../local\" }\nremote = { git = \"https://example.com/remote\" }\nmirrored = { version = \"1\", registry = \"mirror\" }\n",
            )
        },
        expect: Expect::Value(Value::Borrowed(
            "local Normal - ../local crates-io Path; mirrored Normal 1 - mirror Registry; remote Normal - - https://example.com/remote Git; serde_json Normal 1 - crates-io Registry |",
        )),
    },
    Case {
        name: CaseName(
            "a_git_dependency_keeps_the_branch_the_tag_or_the_revision_it_names_by_its_key",
        ),
        word: Word::Succeeds,
        input: || {
            Scenario::Manifest(
                "[package]\nname = \"a\"\n[dependencies]\nb = { git = \"https://example.com/b\", branch = \"main\" }\nr = { git = \"https://example.com/r\", rev = \"0123456\" }\nt = { git = \"https://example.com/t\", tag = \"v1.0.0\" }\n",
            )
        },
        expect: Expect::Value(Value::Borrowed(
            "b Normal - - https://example.com/b Git branch=main; r Normal - - https://example.com/r Git rev=0123456; t Normal - - https://example.com/t Git tag=v1.0.0 |",
        )),
    },
    Case {
        name: CaseName(
            "a_root_patches_packages_into_directories_and_from_git_repositories_for_their_source",
        ),
        word: Word::Succeeds,
        input: || {
            Scenario::Manifest(
                "[workspace]\n[workspace.dependencies]\nz = { git = \"https://example.com/z\" }\n[patch.crates-io]\nx = { path = \"x\" }\nw = { git = \"https://example.com/w\" }\n[patch.'https://example.com/z']\nz = { path = \"vendor/z\", package = \"zed\" }\n[replace]\n\"r:1.0.0\" = { path = \"r\" }\n",
            )
        },
        expect: Expect::Value(Value::Borrowed(
            " | crates-io w https://example.com/w; crates-io x x; https://example.com/z zed vendor/z; crates-io r r",
        )),
    },
    Case {
        name: CaseName("platform_and_workspace_dependencies_retain_their_distinct_settings"),
        word: Word::Succeeds,
        input: || {
            Scenario::TargetDependencies(
                r#"
            [package]
            name = "member"
            [workspace.dependencies]
            alias = { package = "upstream", git = "https://example.com/pkg", rev = "abc" }
            simple = "4"
            [target.'cfg(unix)'.dependencies]
            alias = { workspace = true, optional = true }
            [target.'cfg(unix)'.build-dependencies]
            build = { package = "generator", version = "2", registry = "mirror" }
        "#,
            )
        },
        expect: Expect::Value(Value::Borrowed("mirror")),
    },
    Case {
        name: CaseName("a_manifest_with_neither_a_package_nor_a_workspace_is_refused"),
        word: Word::Refuses,
        input: || Scenario::Manifest("[dependencies]\nx = \"1\"\n"),
        expect: Expect::Error(ManifestSchemaError::Neither),
    },
    Case {
        name: CaseName("a_configuration_names_a_directory"),
        word: Word::Succeeds,
        input: || Scenario::Configuration("[build]\ntarget-dir = \"out\"\n"),
        expect: Expect::Value(Value::Borrowed("out")),
    },
    Case {
        name: CaseName("a_configuration_with_an_empty_target_directory_is_refused"),
        word: Word::Refuses,
        input: || Scenario::Configuration("[build]\ntarget-dir = \"\"\n"),
        expect: Expect::Error(ManifestSchemaError::EmptyTargetDir),
    },
    Case {
        name: CaseName("a_package_without_a_name_is_refused"),
        word: Word::Refuses,
        input: || Scenario::Manifest("[package]\nversion = \"1\"\n"),
        expect: Expect::Error(ManifestSchemaError::Unnamed),
    },
];

fn target_dependencies(text: &str) -> Result<Value, Failure> {
    let schema: ManifestSchema = toml::from_str(text).expect("valid Cargo dependency tables");
    let manifest = Manifest::try_from(schema)?;
    let Section::Present(workspace) = manifest.workspace else {
        panic!("missing workspace");
    };
    let [remote, simple] = workspace.dependencies.as_slice() else {
        panic!("expected the renamed and shorthand dependencies");
    };
    assert_eq!(remote.key.0.as_ref(), "alias");
    assert_eq!(
        remote.package,
        Section::Present(PackageName("upstream".into()))
    );
    assert_eq!(remote.origin, ryo_language::DependencyOrigin::Git);
    assert_eq!(remote.source.0.as_ref(), "https://example.com/pkg");
    assert_eq!(
        remote.checkout.rev,
        Section::Present(Revision("abc".into()))
    );
    assert_eq!(simple.version, Section::Present(Version("4".into())));
    assert_eq!(simple.source.0.as_ref(), "crates-io");
    let [inherited, build] = manifest.dependencies.as_slice() else {
        panic!("expected both target dependency tables");
    };
    assert_eq!(inherited.key.0.as_ref(), "alias");
    assert_eq!(
        inherited.platform,
        Section::Present(Platform("cfg(unix)".into()))
    );
    assert_eq!(inherited.workspace, Inheritance::Workspace);
    assert_eq!(inherited.optional, ryo_language::Optionality::Optional);
    assert_eq!(build.kind, ryo_language::DependencyKind::Build);
    assert_eq!(build.platform, inherited.platform);
    assert_eq!(
        build.package,
        Section::Present(PackageName("generator".into()))
    );
    assert_eq!(build.version, Section::Present(Version("2".into())));
    assert_eq!(build.workspace, Inheritance::Own);
    assert_eq!(build.optional, ryo_language::Optionality::Required);
    Ok(Value::Owned(build.source.0.to_string()))
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::Manifest(text) => {
            let schema: ManifestSchema = toml::from_str(text).unwrap_or_default();
            Manifest::try_from(schema).map(|manifest| {
                let dependencies = manifest
                    .dependencies
                    .iter()
                    .map(|each| {
                        let version = match &each.version {
                            Section::Present(version) => version.0.to_string(),
                            Section::Absent => "-".to_owned(),
                        };
                        let path = match &each.path {
                            Section::Present(path) => path.0.to_string(),
                            Section::Absent => "-".to_owned(),
                        };
                        // A revision is shown only where the table writes one, by its key.
                        let checkout: String = [
                            ("branch", &each.checkout.branch),
                            ("tag", &each.checkout.tag),
                            ("rev", &each.checkout.rev),
                        ]
                        .into_iter()
                        .filter_map(|(key, revision)| match revision {
                            Section::Present(revision) => Some(format!(" {key}={}", revision.0)),
                            Section::Absent => None,
                        })
                        .collect();
                        format!(
                            "{} {:?} {version} {path} {} {:?}{checkout}",
                            each.key, each.kind, each.source.0, each.origin
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                let patches = manifest
                    .patches
                    .iter()
                    .map(|each| {
                        let replacement = match &each.replacement {
                            Replacement::Directory(path) => &path.0,
                            Replacement::Repository(url) => &url.0,
                        };
                        format!(" {} {} {replacement}", each.source.0, each.package)
                    })
                    .collect::<Vec<_>>()
                    .join(";");
                let shown = format!("{dependencies} |{patches}");
                Value::Owned(shown)
            })
        }
        Scenario::TargetDependencies(text) => target_dependencies(text),
        Scenario::Configuration(text) => {
            let schema: ConfigSchema = toml::from_str(text).unwrap_or_default();
            Config::try_from(schema).map(|config| match config.target_dir {
                Section::Present(directory) => Value::Owned(directory.0.into()),
                Section::Absent => Value::Borrowed(""),
            })
        }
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
