//! The shape of a `Pipfile`, which the language does not control, and its conversion into the port's own types: `[packages]` are what
//! the package needs, `[dev-packages]` what developing it needs. A package is a version or a table (`version`, `markers`, `path`,
//! `editable`, `extras`, `git`).

use crate::domain::dependencies::interface::Dependencies as _;
use crate::domain::dependencies::service::DependenciesService;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{
    Checkout, Declared, Interpreter, ManifestPath, Naming, Reference, Requirement, Revision,
    Specifier, Written,
};
use crate::domain::patterns::types::{Directory, PatternPart};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use ryo_language::{DependencyKind, DependencyOrigin, NameText, Optionality, ToolMessage};
use serde::Deserialize;
use std::collections::BTreeMap;

/// A string value read from a `Pipfile`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct PipenvTextSchema(String);

/// A package table key read from a `Pipfile`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct PipenvKeySchema(String);

/// A manifest directory path carried beside a parsed `Pipfile`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PipenvDirectorySchema(Box<str>);

/// A `Pipfile`.
#[derive(Debug, Default, Deserialize)]
struct PipfileSchema {
    /// The packages the project runs with, by name.
    #[serde(default)]
    packages: BTreeMap<PipenvKeySchema, toml::Value>,
    /// The packages it is developed with, by name.
    #[serde(default, rename = "dev-packages")]
    dev_packages: BTreeMap<PipenvKeySchema, toml::Value>,
}

/// A `Pipfile` and the directory it is in, which its paths are from.
#[derive(Debug)]
struct ManifestSchema {
    /// The directory the `Pipfile` is in, from the repository root.
    directory: PipenvDirectorySchema,
    /// What the `Pipfile` says.
    pipfile: PipfileSchema,
}

/// A package written as a table.
#[derive(Debug, Default, Deserialize)]
struct PackageTableSchema {
    /// A directory the package is installed from.
    path: Option<PipenvTextSchema>,
    /// A git repository the package is installed from.
    git: Option<PipenvTextSchema>,
    /// The revision of the git repository the package is taken at: a branch, a tag or a commit.
    #[serde(rename = "ref")]
    revision: Option<PipenvTextSchema>,
    /// A file or URL the package is installed from.
    file: Option<PipenvTextSchema>,
    /// The environment markers the package is needed under.
    markers: Option<PipenvTextSchema>,
    /// The version specifier, as written: `==1.2`, or `*` for any.
    version: Option<PipenvTextSchema>,
}

/// The requirements of one table, all of one kind.
fn requirements(
    packages: BTreeMap<PipenvKeySchema, toml::Value>,
    kind: DependencyKind,
    directory: Directory<'_>,
) -> Result<Vec<Requirement>, ManifestReadingError> {
    let mut out = Vec::with_capacity(packages.len());
    for (name, package) in packages {
        let table: PackageTableSchema = match package {
            toml::Value::String(version) => PackageTableSchema {
                version: Some(PipenvTextSchema(version)),
                ..PackageTableSchema::default()
            },
            toml::Value::Table(table) => table.try_into().map_err(|error: toml::de::Error| {
                ManifestReadingError::Unreadable {
                    reason: ToolMessage::from(format!(
                        "invalid Pipfile package {:?}: {}",
                        name.0,
                        error.message()
                    )),
                }
            })?,
            toml::Value::Integer(_)
            | toml::Value::Float(_)
            | toml::Value::Boolean(_)
            | toml::Value::Datetime(_)
            | toml::Value::Array(_) => {
                return Err(ManifestReadingError::Unreadable {
                    reason: ToolMessage::from(format!(
                        "Pipfile package {:?} must be a version string or table",
                        name.0
                    )),
                });
            }
        };
        let origin = if table.path.is_some() {
            DependencyOrigin::Path
        } else if table.git.is_some() {
            DependencyOrigin::Git
        } else {
            table
                .file
                .as_ref()
                .map_or(DependencyOrigin::Registry, |file| {
                    PackagesService.url_origin(PatternPart(file.0.as_str()))
                })
        };
        let written = match &table.markers {
            Some(markers) => format!("{} ; {}", name.0, markers.0),
            None => name.0,
        };
        let specifier = Specifier(table.version.map_or_else(String::new, |ver| ver.0).into());
        out.push(Requirement {
            exact: DependenciesService.pep440_exactness(&specifier),
            specifier,
            written: Written(written.into()),
            kind,
            optional: Optionality::Required,
            origin,
            checkout: Checkout {
                revision: Revision(table.revision.map_or_else(String::new, |rev| rev.0).into()),
                ..Checkout::default()
            },
            interpreter: Interpreter::default(),
            reference: table.path.map_or(Reference::Named, |path| {
                PackagesService.locating(directory, PatternPart(path.0.as_str()))
            }),
        });
    }
    Ok(out)
}

impl TryFrom<ManifestSchema> for Declared {
    type Error = ManifestReadingError;

    fn try_from(schema: ManifestSchema) -> Result<Self, Self::Error> {
        let directory = Directory(&schema.directory.0);
        let mut all = requirements(schema.pipfile.packages, DependencyKind::Normal, directory)?;
        all.extend(requirements(
            schema.pipfile.dev_packages,
            DependencyKind::Dev,
            directory,
        )?);
        Ok(Self {
            name: Naming::Unnamed,
            members: Vec::new(),
            excludes: Vec::new(),
            requirements: all,
            sources: Vec::new(),
            overrides: Vec::new(),
        })
    }
}

/// What the text of the `Pipfile` at `manifest` declares.
///
/// # Errors
///
/// `Unreadable` when the text is not TOML or a package entry is malformed.
pub(super) fn declared(
    manifest: &ManifestPath,
    text: NameText<'_>,
) -> Result<Declared, ManifestReadingError> {
    let pipfile = toml::from_str(<&str>::from(text)).map_err(|error: toml::de::Error| {
        ManifestReadingError::Unreadable {
            reason: ToolMessage::from(error.message().to_owned()),
        }
    })?;
    Declared::try_from(ManifestSchema {
        directory: PipenvDirectorySchema(PackagesService.directory_of(manifest).0.into()),
        pipfile,
    })
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
