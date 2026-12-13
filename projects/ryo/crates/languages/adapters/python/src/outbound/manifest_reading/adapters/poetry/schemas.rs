//! The shape of the tables Poetry reads in a `pyproject.toml`, which the language does not control, and their conversion into the
//! port's own types: `[tool.poetry]` for the package, `dependencies`, `group.<name>.dependencies` and the legacy `dev-dependencies` for
//! its requirements. A requirement is a version, a table (`version`, `optional`, `path`, `git` with `branch`, `tag` or `rev`, `url`,
//! `markers`, `platform`, `python`, `extras`), or a list of tables.

use super::constants::{INTERPRETER, MAIN};
use crate::domain::packages::constants::TOOL_TABLE;
use crate::domain::packages::types::{
    Checkout, Declared, Interpreter, ManifestPath, Naming, PackageName, Reference, Requirement,
    Revision, Specifier, Written,
};
use crate::domain::patterns::types::{Directory, PatternPart};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use ryo_language::{DependencyKind, DependencyOrigin, NameText, Optionality, ToolMessage};
use serde::Deserialize;
use std::collections::BTreeMap;

/// A string value read from a Poetry table.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct PoetryTextSchema(String);
impl From<PoetryTextSchema> for Specifier {
    fn from(text: PoetryTextSchema) -> Self {
        Self(text.0.into())
    }
}

/// A dependency or group key read from a Poetry table.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct PoetryKeySchema(String);

/// A manifest directory path carried beside a parsed Poetry table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PoetryDirectorySchema(Box<str>);

/// An optional boolean flag read from a Poetry table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
struct PoetryFlagSchema(bool);

/// A `pyproject.toml` and the directory it is in, which its paths are from.
#[derive(Debug)]
struct ManifestSchema {
    /// The directory the `pyproject.toml` is in, from the repository root.
    directory: PoetryDirectorySchema,
    /// What the `[tool.poetry]` table of the `pyproject.toml` says.
    poetry: PoetrySchema,
}

/// A `[tool]`: only its `poetry` table is read, as it is written, then read as the table of its own shape.
#[derive(Debug, Default, Deserialize)]
struct ToolSchema {
    /// The `[tool.poetry]` table.
    poetry: Option<toml::Value>,
}

/// A `[tool.poetry]`.
#[derive(Debug, Default, Deserialize)]
struct PoetrySchema {
    /// The package's name.
    name: Option<PoetryTextSchema>,
    /// The packages it runs with, by name.
    #[serde(default)]
    dependencies: BTreeMap<PoetryKeySchema, toml::Value>,
    /// The packages it is developed with, in Poetry's older form.
    #[serde(default, rename = "dev-dependencies")]
    dev_dependencies: BTreeMap<PoetryKeySchema, toml::Value>,
    /// The groups of dependencies, by name.
    #[serde(default)]
    group: BTreeMap<PoetryKeySchema, GroupSchema>,
}

/// A `[tool.poetry.group.<name>]`.
#[derive(Debug, Default, Deserialize)]
struct GroupSchema {
    /// The packages the group holds, by name.
    #[serde(default)]
    dependencies: BTreeMap<PoetryKeySchema, toml::Value>,
}

/// A dependency written as a table.
#[derive(Debug, Default, Deserialize)]
struct DependencyTableSchema {
    /// Whether the package is only installed for an extra.
    #[serde(default)]
    optional: PoetryFlagSchema,
    /// A directory the package is installed from.
    path: Option<PoetryTextSchema>,
    /// A git repository the package is installed from.
    git: Option<PoetryTextSchema>,
    /// The branch of the git repository the package follows.
    branch: Option<PoetryTextSchema>,
    /// The tag of the git repository the package is taken at.
    tag: Option<PoetryTextSchema>,
    /// The revision of the git repository the package is taken at.
    rev: Option<PoetryTextSchema>,
    /// The versions of Python the package is needed under, as written.
    python: Option<PoetryTextSchema>,
    /// A URL the package is installed from.
    url: Option<PoetryTextSchema>,
    /// The environment markers the package is needed under.
    markers: Option<PoetryTextSchema>,
    /// The platform the package is needed on, as Python names it in `sys.platform` (`linux`, `darwin`, `win32`).
    platform: Option<PoetryTextSchema>,
    /// The version constraint, as written.
    version: Option<PoetryTextSchema>,
}

impl<
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
    D: crate::domain::dependencies::interface::RequirementSyntax + Send + Sync,
> super::adapter::ManifestReadingPoetryAdapter<I, P, D>
{
    /// The requirements a dependency is: one for each table it is written as.
    fn requirements(
        &self,
        name: NameText<'_>,
        dependency: toml::Value,
        kind: DependencyKind,
        directory: Directory<'_>,
    ) -> Result<Vec<Requirement>, ManifestReadingError> {
        let raw_name = <&str>::from(name);
        let unreadable = |error: toml::de::Error| ManifestReadingError::Unreadable {
            reason: ToolMessage::from(format!(
                "invalid Poetry dependency {raw_name:?}: {}",
                error.message()
            )),
        };
        let tables: Vec<DependencyTableSchema> = match dependency {
            toml::Value::Table(table) => vec![table.try_into().map_err(unreadable)?],
            toml::Value::Array(each) => each
                .into_iter()
                .map(|table| table.try_into().map_err(unreadable))
                .collect::<Result<Vec<_>, _>>()?,
            toml::Value::String(version) => vec![DependencyTableSchema {
                version: Some(PoetryTextSchema(version)),
                ..DependencyTableSchema::default()
            }],
            toml::Value::Integer(_)
            | toml::Value::Float(_)
            | toml::Value::Boolean(_)
            | toml::Value::Datetime(_) => {
                return Err(ManifestReadingError::Unreadable {
                    reason: ToolMessage::from(format!(
                        "Poetry dependency {raw_name:?} must be a version string, table, or array of tables"
                    )),
                });
            }
        };
        Ok(tables
            .into_iter()
            .map(|table| {
                let platform = table
                    .platform
                    .as_ref()
                    .map(|platform| format!("sys_platform == '{}'", platform.0));
                let written = match (&table.markers, platform) {
                    (Some(markers), Some(platform)) => {
                        format!("{raw_name} ; ({}) and {platform}", markers.0)
                    }
                    (Some(markers), None) => format!("{raw_name} ; {}", markers.0),
                    (None, Some(platform)) => format!("{raw_name} ; {platform}"),
                    (None, None) => raw_name.to_owned(),
                };
                let optional = if table.optional.0 {
                    Optionality::Optional
                } else {
                    Optionality::Required
                };
                let origin = if table.path.is_some() {
                    DependencyOrigin::Path
                } else if table.git.is_some() {
                    DependencyOrigin::Git
                } else if table.url.is_some() {
                    DependencyOrigin::Url
                } else {
                    DependencyOrigin::Registry
                };
                let specifier = table
                    .version
                    .map_or_else(|| Specifier(Box::default()), Specifier::from);
                let checkout = Checkout {
                    branch: Revision(
                        table
                            .branch
                            .map_or_else(String::new, |branch| branch.0)
                            .into(),
                    ),
                    tag: Revision(table.tag.map_or_else(String::new, |tag| tag.0).into()),
                    revision: Revision(table.rev.map_or_else(String::new, |rev| rev.0).into()),
                };
                Requirement {
                    checkout,
                    interpreter: Interpreter(
                        table.python.map_or_else(String::new, |py| py.0).into(),
                    ),
                    exact: self.policies.dependencies.poetry_exactness(&specifier),
                    specifier,
                    written: Written(written.into()),
                    kind,
                    optional,
                    origin,
                    reference: table.path.map_or(Reference::Named, |path| {
                        self.policies
                            .packages
                            .locating(directory, PatternPart(path.0.as_str()))
                    }),
                }
            })
            .collect())
    }
    /// Project a decoded manifest through the selected policies.
    fn convert(&self, schema: ManifestSchema) -> Result<Declared, ManifestReadingError> {
        let poetry = schema.poetry;
        let directory = Directory(&schema.directory.0);
        let mut all = Vec::new();
        let mut table = |dependencies: BTreeMap<PoetryKeySchema, toml::Value>,
                         kind: DependencyKind|
         -> Result<(), ManifestReadingError> {
            for (name, dependency) in dependencies {
                if name.0 != INTERPRETER {
                    all.extend(self.requirements(
                        NameText::from(name.0.as_str()),
                        dependency,
                        kind,
                        directory,
                    )?);
                }
            }
            Ok(())
        };
        table(poetry.dependencies, DependencyKind::Normal)?;
        for (name, group) in poetry.group {
            let kind = if name.0 == MAIN {
                DependencyKind::Normal
            } else {
                DependencyKind::Dev
            };
            table(group.dependencies, kind)?;
        }
        table(poetry.dev_dependencies, DependencyKind::Dev)?;
        Ok(Declared {
            name: poetry.name.map_or(Naming::Unnamed, |name| {
                Naming::Named(PackageName(name.0.into()))
            }),
            members: Vec::new(),
            excludes: Vec::new(),
            requirements: all,
            sources: Vec::new(),
            overrides: Vec::new(),
        })
    }
    /// What the Poetry tables of the text of the `pyproject.toml` at `manifest` declare.
    ///
    /// # Errors
    ///
    /// `Unreadable` when the text is not TOML.
    pub(super) fn declared(
        &self,
        manifest: &ManifestPath,
        text: NameText<'_>,
    ) -> Result<Declared, ManifestReadingError> {
        let unreadable = |error: toml::de::Error| ManifestReadingError::Unreadable {
            reason: ToolMessage::from(error.message().to_owned()),
        };
        let pyproject: toml::Table = toml::from_str(<&str>::from(text)).map_err(unreadable)?;
        let tool = match pyproject.get(TOOL_TABLE) {
            Some(table) => table.clone().try_into::<ToolSchema>().map_err(unreadable)?,
            None => ToolSchema::default(),
        };
        let poetry = match tool.poetry {
            Some(table) => table.try_into::<PoetrySchema>().map_err(unreadable)?,
            None => PoetrySchema::default(),
        };
        self.convert(ManifestSchema {
            directory: PoetryDirectorySchema(
                self.policies.packages.directory_of(manifest).0.into(),
            ),
            poetry,
        })
    }
}
#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
