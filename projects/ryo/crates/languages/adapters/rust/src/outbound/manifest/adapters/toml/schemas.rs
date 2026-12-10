// one manifest wire format: the sections of Cargo.toml mirror one schema family (package, targets, dependencies, workspace, lints, config), converted together into one Manifest; the spec places one schemas.rs for an adapter.
//! The shape of a `Cargo.toml` and of a `.cargo/config.toml`, which the language does not control, and their conversion into the
//! port's own types.

use crate::domain::workspaces::types::Reason;
use std::collections::BTreeMap;

use ryo_language::{DependencyKind, DependencyOrigin, Optionality};
use serde::Deserialize;

use super::constants::{CRATES_IO, REPLACED_VERSION};
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::types::BindingName;
use crate::domain::rust_targets::types::Build;
use crate::domain::rust_targets::types::Checkout;
use crate::domain::rust_targets::types::Config;
use crate::domain::rust_targets::types::DependencySection;
use crate::domain::rust_targets::types::Discovery;
use crate::domain::rust_targets::types::Inheritance;
use crate::domain::rust_targets::types::LibrarySection;
use crate::domain::rust_targets::types::Manifest;
use crate::domain::rust_targets::types::PackageName;
use crate::domain::rust_targets::types::PackageSection;
use crate::domain::rust_targets::types::Patch;
use crate::domain::rust_targets::types::Pattern;
use crate::domain::rust_targets::types::Platform;
use crate::domain::rust_targets::types::Replacement;
use crate::domain::rust_targets::types::Revision;
use crate::domain::rust_targets::types::Source;
use crate::domain::rust_targets::types::TargetName;
use crate::domain::rust_targets::types::TargetSection;
use crate::domain::rust_targets::types::Version;
use crate::domain::rust_targets::types::WorkspaceDependency;
use crate::domain::rust_targets::types::WorkspaceSection;
use crate::domain::rust_targets::types::WrittenPath;
use crate::outbound::manifest::errors::ManifestError;

/// A `Cargo.toml`.
#[derive(Debug, Default, Deserialize)]
// ignore: idiomatic.arch/no-deep-stored-types - Cargo.toml wire format has four nested tables ([target.<cfg>.dependencies.<name>])
pub(super) struct ManifestSchema {
    /// The `[package]` table, absent from a virtual workspace manifest.
    package: Option<PackageSchema>,
    /// The `[workspace]` table, present on a workspace root.
    workspace: Option<WorkspaceSchema>,
    /// The `[lib]` table, which may move the library's root file.
    lib: Option<LibrarySchema>,
    /// The `[[bin]]` targets the manifest names.
    #[serde(default)]
    bin: Vec<TargetSchema>,
    /// The `[[example]]` targets the manifest names.
    #[serde(default)]
    example: Vec<TargetSchema>,
    /// The `[[test]]` targets the manifest names.
    #[serde(default)]
    test: Vec<TargetSchema>,
    /// The `[[bench]]` targets the manifest names.
    #[serde(default)]
    bench: Vec<TargetSchema>,
    /// The `[dependencies]`, by the name the package uses them under.
    #[serde(default)]
    dependencies: BTreeMap<TomlTextSchema, DependencySchema>,
    /// The `[dev-dependencies]`, by the name the package uses them under.
    #[serde(default, rename = "dev-dependencies", alias = "dev_dependencies")]
    dev_dependencies: BTreeMap<TomlTextSchema, DependencySchema>,
    /// The `[build-dependencies]`, by the name the package uses them under.
    #[serde(default, rename = "build-dependencies", alias = "build_dependencies")]
    build_dependencies: BTreeMap<TomlTextSchema, DependencySchema>,
    /// The `[target.<cfg>]` tables of platform-specific dependencies, by their condition.
    #[serde(default)]
    target: BTreeMap<TomlTextSchema, PlatformSchema>,
    /// The `[lints]` table, read only for whether it inherits the workspace's.
    lints: Option<LintsSchema>,
    /// The `[patch.<source>]` tables, which put a dependency of a source somewhere else.
    #[serde(default)]
    patch: BTreeMap<TomlTextSchema, BTreeMap<TomlTextSchema, DependencySchema>>,
    /// The `[replace]` table, the older way to put a dependency somewhere else.
    #[serde(default)]
    replace: BTreeMap<TomlTextSchema, DependencySchema>,
}

/// A `[package]`.
#[derive(Debug, Default, Deserialize)]
struct PackageSchema {
    /// The package's name, empty when the manifest left it out.
    #[serde(default)]
    name: TomlTextSchema,
    /// The path of the workspace root the package names explicitly.
    workspace: Option<TomlTextSchema>,
    /// Where the build script is, or whether there is one.
    build: Option<BuildSchema>,
    /// Whether Cargo discovers the library at its default path.
    autolib: Option<TomlFlagSchema>,
    /// Whether Cargo discovers binaries under `src/bin/`.
    autobins: Option<TomlFlagSchema>,
    /// Whether Cargo discovers examples under `examples/`.
    autoexamples: Option<TomlFlagSchema>,
    /// Whether Cargo discovers integration tests under `tests/`.
    autotests: Option<TomlFlagSchema>,
    /// Whether Cargo discovers benches under `benches/`.
    autobenches: Option<TomlFlagSchema>,
    /// Every other key of the package, kept to tell which values are inherited from the workspace.
    #[serde(flatten)]
    rest: BTreeMap<TomlTextSchema, toml::Value>,
}

/// How a package says its build script is.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum BuildSchema {
    /// `build = true` or `false`: the default script, or none.
    Enabled(TomlFlagSchema),
    /// `build = "path"`: the script at that path.
    At(TomlTextSchema),
}

/// A `[lib]`.
#[derive(Debug, Default, Deserialize)]
struct LibrarySchema {
    /// The library's root file, when not `src/lib.rs`.
    path: Option<TomlTextSchema>,
    /// The library's crate name, when not the package's.
    name: Option<TomlTextSchema>,
}

/// A `[[bin]]`, `[[example]]`, `[[test]]` or `[[bench]]`.
#[derive(Debug, Default, Deserialize)]
struct TargetSchema {
    /// The target's name, defaulted from its file when absent.
    name: Option<TomlTextSchema>,
    /// The target's root file, defaulted from its name when absent.
    path: Option<TomlTextSchema>,
}

/// The dependencies of one platform.
#[derive(Debug, Default, Deserialize)]
struct PlatformSchema {
    /// The platform's `[dependencies]`.
    #[serde(default)]
    dependencies: BTreeMap<TomlTextSchema, DependencySchema>,
    /// The platform's `[dev-dependencies]`.
    #[serde(default, rename = "dev-dependencies", alias = "dev_dependencies")]
    dev_dependencies: BTreeMap<TomlTextSchema, DependencySchema>,
    /// The platform's `[build-dependencies]`.
    #[serde(default, rename = "build-dependencies", alias = "build_dependencies")]
    build_dependencies: BTreeMap<TomlTextSchema, DependencySchema>,
}

/// A `[workspace]`.
#[derive(Debug, Default, Deserialize)]
struct WorkspaceSchema {
    /// The globs of the member packages' directories.
    #[serde(default)]
    members: Vec<TomlTextSchema>,
    /// The globs of directories that are not members.
    #[serde(default)]
    exclude: Vec<TomlTextSchema>,
    /// The `[workspace.dependencies]` members inherit with `workspace = true`.
    #[serde(default)]
    dependencies: BTreeMap<TomlTextSchema, DependencySchema>,
}

/// A `[lints]`.
#[derive(Debug, Default, Deserialize)]
struct LintsSchema {
    /// Whether the package takes its lints from the workspace.
    workspace: Option<TomlFlagSchema>,
}

/// A `.cargo/config.toml`.
#[derive(Debug, Default, Deserialize)]
pub(super) struct ConfigSchema {
    /// The `[build]` table, read for where the build output goes.
    build: Option<BuildConfigSchema>,
}

/// The `[build]` of a configuration.
#[derive(Debug, Default, Deserialize)]
struct BuildConfigSchema {
    /// The `target-dir` the configuration moves the build output to.
    #[serde(default, rename = "target-dir")]
    target_dir: Option<TomlTextSchema>,
}

/// A part that may be absent.
fn section<T>(value: Option<T>) -> Section<T> {
    value.map_or(Section::Absent, Section::Present)
}

/// A part that may be absent and is text, as the type that names the text.
fn text<T>(value: Option<TomlTextSchema>, make: impl FnOnce(TomlTextSchema) -> T) -> Section<T> {
    section(value.map(make))
}

/// A target table as the port has it.
fn target(schema: TargetSchema) -> TargetSection {
    TargetSection {
        name: text(schema.name, |raw| TargetName(raw.0.into())),
        path: text(schema.path, |raw| WrittenPath(raw.0.into())),
    }
}

/// A value of the package, as far as whether it is taken from the workspace is concerned: `version.workspace = true`.
#[derive(Debug, Default, Deserialize)]
struct InheritedSchema {
    /// `true` when the value is taken from the workspace.
    workspace: Option<TomlFlagSchema>,
}

/// `yes` when the manifest gives `flag` the value `wanted`, else `no`.
fn chosen<T>(flag: Option<TomlFlagSchema>, wanted: TomlFlagSchema, yes: T, no: T) -> T {
    if flag == Some(wanted) { yes } else { no }
}

/// Whether a value of the package is taken from the workspace.
fn inherited(value: &toml::Value) -> Inheritance {
    if value
        .clone()
        .try_into::<InheritedSchema>()
        .is_ok_and(|each| each.workspace == Some(TomlFlagSchema(true)))
    {
        Inheritance::Workspace
    } else {
        Inheritance::Own
    }
}

/// Why a manifest or a configuration is refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum ManifestSchemaError {
    /// It has neither a `[package]` nor a `[workspace]`.
    #[error("no `package` or `workspace` section")]
    Neither,
    /// Its `[package]` has no name.
    #[error("the package has no name")]
    Unnamed,
    /// A configuration names an empty directory for the outputs.
    #[error("`build.target-dir` is empty")]
    EmptyTargetDir,
}

/// The `[workspace]` of a manifest: its members, what it leaves out and the dependencies its members inherit.
fn workspace_section(workspace: WorkspaceSchema) -> WorkspaceSection {
    WorkspaceSection {
        members: workspace
            .members
            .into_iter()
            .map(|each| Pattern(each.0.into()))
            .collect(),
        exclude: workspace
            .exclude
            .into_iter()
            .map(|each| Pattern(each.0.into()))
            .collect(),
        dependencies: workspace_dependencies(workspace.dependencies),
    }
}

impl TryFrom<ManifestSchema> for Manifest {
    type Error = ManifestSchemaError;

    fn try_from(schema: ManifestSchema) -> Result<Self, Self::Error> {
        if schema.package.is_none() && schema.workspace.is_none() {
            return Err(ManifestSchemaError::Neither);
        }
        if schema
            .package
            .as_ref()
            .is_some_and(|package| package.name.0.is_empty())
        {
            return Err(ManifestSchemaError::Unnamed);
        }
        let everywhere = Section::Absent;
        let mut found = dependencies(schema.dependencies, DependencyKind::Normal, &everywhere);
        found.extend(dependencies(
            schema.dev_dependencies,
            DependencyKind::Dev,
            &everywhere,
        ));
        found.extend(dependencies(
            schema.build_dependencies,
            DependencyKind::Build,
            &everywhere,
        ));
        for (platform, each) in schema.target {
            let platform = Section::Present(Platform(platform.0.into()));
            found.extend(dependencies(
                each.dependencies,
                DependencyKind::Normal,
                &platform,
            ));
            found.extend(dependencies(
                each.dev_dependencies,
                DependencyKind::Dev,
                &platform,
            ));
            found.extend(dependencies(
                each.build_dependencies,
                DependencyKind::Build,
                &platform,
            ));
        }
        let inherits = found
            .iter()
            .any(|each| each.workspace == Inheritance::Workspace)
            || schema
                .lints
                .is_some_and(|lints| lints.workspace == Some(TomlFlagSchema(true)))
            || schema.package.as_ref().is_some_and(|package| {
                package
                    .rest
                    .values()
                    .any(|value| inherited(value) == Inheritance::Workspace)
            });
        let inherits = chosen(
            Some(TomlFlagSchema(inherits)),
            TomlFlagSchema(true),
            Inheritance::Workspace,
            Inheritance::Own,
        );
        let automatic = |flag: Option<TomlFlagSchema>| {
            chosen(
                flag,
                TomlFlagSchema(false),
                Discovery::Declared,
                Discovery::Automatic,
            )
        };
        Ok(Self {
            package: section(schema.package.map(|package| PackageSection {
                name: PackageName(package.name.0.into()),
                workspace: text(package.workspace, |raw| WrittenPath(raw.0.into())),
                build: match package.build {
                    None | Some(BuildSchema::Enabled(TomlFlagSchema(true))) => Build::Found,
                    Some(BuildSchema::Enabled(TomlFlagSchema(false))) => Build::Disabled,
                    Some(BuildSchema::At(path)) => Build::At(WrittenPath(path.0.into())),
                },
                autolib: automatic(package.autolib),
                autobins: automatic(package.autobins),
                autoexamples: automatic(package.autoexamples),
                autotests: automatic(package.autotests),
                autobenches: automatic(package.autobenches),
            })),
            workspace: section(schema.workspace.map(workspace_section)),
            lib: section(schema.lib.map(|lib| LibrarySection {
                path: text(lib.path, |raw| WrittenPath(raw.0.into())),
                name: text(lib.name, |raw| TargetName(raw.0.into())),
            })),
            bins: schema.bin.into_iter().map(target).collect(),
            examples: schema.example.into_iter().map(target).collect(),
            tests: schema.test.into_iter().map(target).collect(),
            benches: schema.bench.into_iter().map(target).collect(),
            dependencies: found,
            patches: patches(schema.patch, schema.replace),
            inherits,
        })
    }
}

impl TryFrom<ConfigSchema> for Config {
    type Error = ManifestSchemaError;

    fn try_from(schema: ConfigSchema) -> Result<Self, Self::Error> {
        let target_dir = schema.build.and_then(|build| build.target_dir);
        if target_dir.as_ref().is_some_and(|text| text.0.is_empty()) {
            return Err(ManifestSchemaError::EmptyTargetDir);
        }
        Ok(Self {
            target_dir: text(target_dir, |raw| WrittenPath(raw.0.into())),
        })
    }
}

impl TryFrom<&str> for Manifest {
    type Error = ManifestError;

    fn try_from(text: &str) -> Result<Self, Self::Error> {
        let schema: ManifestSchema =
            toml::from_str(text).map_err(|error| ManifestError::Unreadable {
                reason: Reason(error.message().into()),
            })?;
        Self::try_from(schema).map_err(|error| ManifestError::Unreadable {
            reason: Reason(error.to_string().into()),
        })
    }
}

impl TryFrom<&str> for Config {
    type Error = ManifestError;

    fn try_from(text: &str) -> Result<Self, Self::Error> {
        let schema: ConfigSchema =
            toml::from_str(text).map_err(|error| ManifestError::Unreadable {
                reason: Reason(error.message().into()),
            })?;
        Self::try_from(schema).map_err(|error| ManifestError::Unreadable {
            reason: Reason(error.to_string().into()),
        })
    }
}

/// String value or table key deserialized transparently from TOML.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct TomlTextSchema(String);

/// Boolean value deserialized transparently from TOML.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
struct TomlFlagSchema(bool);

/// A dependency: a version alone, or a table.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum DependencySchema {
    /// `name = "1.2"`: a registry dependency by version alone.
    Version(TomlTextSchema),
    /// `name = { .. }`: a dependency with its source, rename and flags.
    Detailed(DetailedSchema),
}

/// A dependency written as a table.
#[derive(Debug, Default, Deserialize)]
struct DetailedSchema {
    /// The version requirement.
    version: Option<TomlTextSchema>,
    /// The directory of a dependency taken from the file system.
    path: Option<TomlTextSchema>,
    /// The repository URL of a dependency taken from git.
    git: Option<TomlTextSchema>,
    /// The branch of the git repository the dependency follows.
    branch: Option<TomlTextSchema>,
    /// The tag of the git repository the dependency is taken at.
    tag: Option<TomlTextSchema>,
    /// The revision of the git repository the dependency is taken at.
    rev: Option<TomlTextSchema>,
    /// The registry a dependency comes from, when not crates.io.
    registry: Option<TomlTextSchema>,
    /// The package's real name, when the dependency is renamed.
    package: Option<TomlTextSchema>,
    /// Whether the dependency is only built behind a feature.
    optional: Option<TomlFlagSchema>,
    /// Whether the dependency is taken from the workspace's `[workspace.dependencies]`.
    workspace: Option<TomlFlagSchema>,
}

/// Where a dependency written as a table is taken from when it names no directory: its git repository, else its registry, else
/// crates.io.
fn source_of(each: &DetailedSchema) -> Source {
    Source(
        each.git
            .as_ref()
            .map(|text| text.0.as_str())
            .or_else(|| each.registry.as_ref().map(|text| text.0.as_str()))
            .unwrap_or(CRATES_IO)
            .into(),
    )
}

/// Where a dependency written as a table says its package comes from: its directory, else its git repository, else a registry.
fn origin_of(each: &DetailedSchema) -> DependencyOrigin {
    if each.path.is_some() {
        DependencyOrigin::Path
    } else if each.git.is_some() {
        DependencyOrigin::Git
    } else {
        DependencyOrigin::Registry
    }
}

/// The revision of its git repository a dependency written as a table names, by the key it writes it under.
fn checkout_of(each: &DetailedSchema) -> Checkout {
    Checkout {
        branch: text(each.branch.clone(), |raw| Revision(raw.0.into())),
        tag: text(each.tag.clone(), |raw| Revision(raw.0.into())),
        rev: text(each.rev.clone(), |raw| Revision(raw.0.into())),
    }
}

/// The packages `[patch]` and `[replace]` put in directories or take from git repositories.
fn patches(
    patch: BTreeMap<TomlTextSchema, BTreeMap<TomlTextSchema, DependencySchema>>,
    replace: BTreeMap<TomlTextSchema, DependencySchema>,
) -> Vec<Patch> {
    let mut found = Vec::new();
    for (source, table) in patch {
        for (key, schema) in table {
            if let DependencySchema::Detailed(each) = schema
                && let Some(replacement) = replacement_of(each.path, each.git)
            {
                found.push(Patch {
                    source: Source(source.0.clone().into()),
                    package: PackageName(each.package.unwrap_or(key).0.into()),
                    replacement,
                });
            }
        }
    }
    // A `[replace]` key is `name:version` of a crates.io package.
    for (key, schema) in replace {
        if let DependencySchema::Detailed(each) = schema
            && let Some(replacement) = replacement_of(each.path, each.git)
        {
            let name = key
                .0
                .split_once(REPLACED_VERSION)
                .map_or(key.0.as_str(), |(name, _)| name);
            found.push(Patch {
                source: Source(CRATES_IO.into()),
                package: PackageName(name.into()),
                replacement,
            });
        }
    }
    found
}

/// Where a patch takes its package from: the directory it names, else the git repository; none when it names neither.
fn replacement_of(
    path: Option<TomlTextSchema>,
    git: Option<TomlTextSchema>,
) -> Option<Replacement> {
    path.map(|path| Replacement::Directory(WrittenPath(path.0.into())))
        .or_else(|| git.map(|url| Replacement::Repository(Source(url.0.into()))))
}

/// The dependencies of one table, each as the port has it.
fn dependencies(
    table: BTreeMap<TomlTextSchema, DependencySchema>,
    kind: DependencyKind,
    platform: &Section<Platform>,
) -> Vec<DependencySection> {
    table
        .into_iter()
        .map(|(key, schema)| match schema {
            DependencySchema::Version(version) => DependencySection {
                key: BindingName(key.0.into()),
                kind,
                platform: platform.clone(),
                version: Section::Present(Version(version.0.into())),
                path: Section::Absent,
                package: Section::Absent,
                source: Source(CRATES_IO.into()),
                origin: DependencyOrigin::Registry,
                optional: Optionality::Required,
                workspace: Inheritance::Own,
                checkout: Checkout::default(),
            },
            DependencySchema::Detailed(each) => DependencySection {
                key: BindingName(key.0.into()),
                kind,
                platform: platform.clone(),
                source: source_of(&each),
                origin: origin_of(&each),
                checkout: checkout_of(&each),
                version: text(each.version, |raw| Version(raw.0.into())),
                path: text(each.path, |raw| WrittenPath(raw.0.into())),
                package: text(each.package, |raw| PackageName(raw.0.into())),
                optional: chosen(
                    each.optional,
                    TomlFlagSchema(true),
                    Optionality::Optional,
                    Optionality::Required,
                ),
                workspace: chosen(
                    each.workspace,
                    TomlFlagSchema(true),
                    Inheritance::Workspace,
                    Inheritance::Own,
                ),
            },
        })
        .collect()
}

/// The dependencies of the `[workspace.dependencies]` table, each as the port has it.
fn workspace_dependencies(
    table: BTreeMap<TomlTextSchema, DependencySchema>,
) -> Vec<WorkspaceDependency> {
    table
        .into_iter()
        .map(|(key, schema)| match schema {
            DependencySchema::Version(version) => WorkspaceDependency {
                key: BindingName(key.0.into()),
                version: Section::Present(Version(version.0.into())),
                path: Section::Absent,
                package: Section::Absent,
                source: Source(CRATES_IO.into()),
                origin: DependencyOrigin::Registry,
                checkout: Checkout::default(),
            },
            DependencySchema::Detailed(each) => WorkspaceDependency {
                key: BindingName(key.0.into()),
                source: source_of(&each),
                origin: origin_of(&each),
                checkout: checkout_of(&each),
                version: text(each.version, |raw| Version(raw.0.into())),
                path: text(each.path, |raw| WrittenPath(raw.0.into())),
                package: text(each.package, |raw| PackageName(raw.0.into())),
            },
        })
        .collect()
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
