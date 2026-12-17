//! The shape of a `Pipfile`, which the language does not control, and its conversion into the port's own types: `[packages]` are what
//! the package needs, `[dev-packages]` what developing it needs. A package is a version or a table (`version`, `markers`, `path`,
//! `editable`, `extras`, `git`).
use super::adapter::ManifestReadingPipenvAdapter;
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::{
    Checkout, Declared, Interpreter, ManifestPath, Naming, Reference, Requirement, Revision,
    Specifier, Written,
};
use crate::domain::patterns::types::{Directory, PatternPart};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use ryo_language::DependencyKind;
use ryo_language::DependencyOrigin;
use ryo_language::NameText;
use ryo_language::Optionality;
use ryo_language::author::types::ToolMessage;
use serde::Deserialize;
use std::collections::BTreeMap;
use toml::Value;
use toml::de::Error as DeError;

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
    packages: BTreeMap<PipenvKeySchema, Value>,
    /// The packages it is developed with, by name.
    #[serde(default, rename = "dev-packages")]
    dev_packages: BTreeMap<PipenvKeySchema, Value>,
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

impl From<PipenvTextSchema> for Specifier {
    fn from(text: PipenvTextSchema) -> Self {
        Self(text.0.into())
    }
}

impl<I, P: PackagesServicePort, D: DependenciesServicePort> ManifestReadingPipenvAdapter<I, P, D> {
    /// The requirements of one table, all of one kind.
    fn requirements(
        &self,
        packages: BTreeMap<PipenvKeySchema, Value>,
        kind: DependencyKind,
        directory: Directory<'_>,
    ) -> Result<Vec<Requirement>, ManifestReadingError> {
        let mut out = Vec::with_capacity(packages.len());
        for (name, package) in packages {
            let table: PackageTableSchema =
                match package {
                    Value::String(version) => PackageTableSchema {
                        version: Some(PipenvTextSchema(version)),
                        ..PackageTableSchema::default()
                    },
                    Value::Table(table) => table.try_into().map_err(|error: DeError| {
                        ManifestReadingError::Unreadable {
                            reason: ToolMessage::from(format!(
                                "invalid Pipfile package {:?}: {}",
                                name.0,
                                error.message()
                            )),
                        }
                    })?,
                    Value::Integer(_)
                    | Value::Float(_)
                    | Value::Boolean(_)
                    | Value::Datetime(_)
                    | Value::Array(_) => {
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
                        self.requirements
                            .packages
                            .url_origin(PatternPart(file.0.as_str()))
                    })
            };
            let written = match &table.markers {
                Some(markers) => format!("{} ; {}", name.0, markers.0),
                None => name.0,
            };
            let specifier = Specifier::from(table.version.unwrap_or_default());
            out.push(Requirement {
                exact: self.requirements.dependencies.pep440_exactness(&specifier),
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
                    self.requirements
                        .packages
                        .locating(directory, PatternPart(path.0.as_str()))
                }),
            });
        }
        Ok(out)
    }

    /// Translate Pipfile packages and development requirements into a package declaration.
    fn project(&self, schema: ManifestSchema) -> Result<Declared, ManifestReadingError> {
        let directory = Directory(&schema.directory.0);
        let mut all =
            self.requirements(schema.pipfile.packages, DependencyKind::Normal, directory)?;
        all.extend(self.requirements(
            schema.pipfile.dev_packages,
            DependencyKind::Dev,
            directory,
        )?);
        Ok(Declared {
            name: Naming::Unnamed,
            members: Vec::new(),
            excludes: Vec::new(),
            requirements: all,
            sources: Vec::new(),
            overrides: Vec::new(),
        })
    }

    /// What the text of the `Pipfile` at `manifest` declares.
    ///
    /// # Errors
    ///
    /// `Unreadable` when the text is not TOML or a package entry is malformed.
    pub(super) fn declared(
        &self,
        manifest: &ManifestPath,
        text: NameText<'_>,
    ) -> Result<Declared, ManifestReadingError> {
        let pipfile = toml::from_str(<&str>::from(text)).map_err(|error: DeError| {
            ManifestReadingError::Unreadable {
                reason: ToolMessage::from(error.message().to_owned()),
            }
        })?;
        self.project(ManifestSchema {
            directory: PipenvDirectorySchema(Directory::from(manifest).0.into()),
            pipfile,
        })
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
