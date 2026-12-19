//! The shape of the tables `uv` reads in a `pyproject.toml`, which the language does not control, and their conversion into the port's
//! own types: `[tool.uv.workspace]` for the members of a workspace and what it leaves out, `[tool.uv.sources]` for where a package
//! of the repository is found, and at which revision of a git repository, and `override-dependencies` for the requirements that take
//! the place of others.
use super::adapter::ManifestReadingUvAdapter;
use crate::domain::packages::constants::TOOL_TABLE;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::{
    Checkout, Declared, ManifestPath, Marker, Naming, PackageName, Redirect, Reference, Revision,
    Written,
};
use crate::domain::patterns::types::{Directory, Pattern, PatternPart};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use ryo_language::DependencyOrigin;
use ryo_language::NameText;
use ryo_language::author::types::ToolMessage;
use serde::Deserialize;
use std::collections::BTreeMap;
use toml::de::Error as DeError;
use toml::{Table, Value};

/// A string value read from a `uv` table.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct UvTextSchema(String);

/// A source table key read from `[tool.uv.sources]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct UvKeySchema(String);

/// A manifest directory path carried beside a parsed `uv` table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UvDirectorySchema(Box<str>);

/// A boolean flag read from a `uv` source entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
struct UvFlagSchema(bool);

/// A `pyproject.toml` and the directory it is in, which its paths are from.
#[derive(Debug)]
struct ManifestSchema {
    /// The directory the `pyproject.toml` is in, from the repository root.
    directory: UvDirectorySchema,
    /// What the `[tool.uv]` table of the `pyproject.toml` says.
    uv: UvSchema,
}

/// A `[tool]`: only its `uv` table is read, as it is written, then read as the table of its own shape.
#[derive(Debug, Default, Deserialize)]
struct ToolSchema {
    /// The `[tool.uv]` table.
    uv: Option<Value>,
}

/// A `[tool.uv]`.
#[derive(Debug, Default, Deserialize)]
struct UvSchema {
    /// The workspace the project roots, when it roots one.
    workspace: Option<WorkspaceSchema>,
    /// Where each package comes from, by name.
    #[serde(default)]
    sources: BTreeMap<UvKeySchema, SourceSchema>,
    /// The requirements that take the place of every requirement of the same name, as written.
    #[serde(default, rename = "override-dependencies")]
    override_dependencies: Vec<UvTextSchema>,
}

/// A `[tool.uv.workspace]`.
#[derive(Debug, Default, Deserialize)]
struct WorkspaceSchema {
    /// The globs of the workspace's member directories.
    #[serde(default)]
    members: Vec<UvTextSchema>,
    /// The globs of the directories the members leave out.
    #[serde(default)]
    exclude: Vec<UvTextSchema>,
}

/// The source of a package: one, or one for each marker.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum SourceSchema {
    /// One source for every environment.
    One(SourceEntrySchema),
    /// One source for each environment marker.
    Each(Vec<SourceEntrySchema>),
}

/// One source. A `workspace = true` source names a member, which the requirement's own name finds; `path` sends a requirement to a
/// directory, or, outside the repository, away from every package of it; a `git`, `url` or `index` source names no directory of it.
#[derive(Debug, Default, Deserialize)]
struct SourceEntrySchema {
    /// A directory the package comes from.
    path: Option<UvTextSchema>,
    /// Whether the package is a member of the workspace.
    workspace: Option<UvFlagSchema>,
    /// A git repository the package comes from.
    git: Option<UvTextSchema>,
    /// The branch of the git repository the package follows.
    branch: Option<UvTextSchema>,
    /// The tag of the git repository the package is taken at.
    tag: Option<UvTextSchema>,
    /// The revision of the git repository the package is taken at.
    rev: Option<UvTextSchema>,
    /// A URL the package comes from.
    url: Option<UvTextSchema>,
    /// A package index the package comes from.
    index: Option<UvTextSchema>,
    /// The environment marker the source applies under.
    marker: Option<UvTextSchema>,
}

impl From<UvTextSchema> for Pattern {
    fn from(text: UvTextSchema) -> Self {
        Self(text.0.into())
    }
}

impl<I, P: PackagesServicePort> ManifestReadingUvAdapter<I, P> {
    /// Translate workspace globs, redirects and overrides into a package declaration.
    fn project(&self, schema: ManifestSchema) -> Declared {
        let uv = schema.uv;
        let workspace = uv.workspace.unwrap_or_default();
        let directory = Directory(&schema.directory.0);
        let mut sources = Vec::new();
        for (name, source) in uv.sources {
            let entries = match source {
                SourceSchema::One(entry) => vec![entry],
                SourceSchema::Each(entries) => entries,
            };
            for entry in entries {
                let origin = if entry.path.is_some() {
                    DependencyOrigin::Path
                } else if entry.workspace == Some(UvFlagSchema(true)) {
                    DependencyOrigin::Workspace
                } else if entry.git.is_some() {
                    DependencyOrigin::Git
                } else if entry.url.is_some() {
                    DependencyOrigin::Url
                } else if entry.index.is_some() {
                    DependencyOrigin::Registry
                } else {
                    continue;
                };
                sources.push(Redirect {
                    name: PackageName(name.0.clone().into()),
                    location: entry.path.and_then(|path| {
                        match self
                            .packages
                            .locating(directory, PatternPart(path.0.as_str()))
                        {
                            Reference::Located(location) => Some(location),
                            Reference::Named | Reference::Unresolvable => None,
                        }
                    }),
                    origin,
                    marker: Marker(
                        entry
                            .marker
                            .map_or_else(String::new, |marker| marker.0)
                            .into(),
                    ),
                    checkout: Checkout {
                        branch: Revision(
                            entry
                                .branch
                                .map_or_else(String::new, |branch| branch.0)
                                .into(),
                        ),
                        tag: Revision(entry.tag.map_or_else(String::new, |tag| tag.0).into()),
                        revision: Revision(entry.rev.map_or_else(String::new, |rev| rev.0).into()),
                    },
                });
            }
        }
        Declared {
            name: Naming::Unnamed,
            members: workspace.members.into_iter().map(Pattern::from).collect(),
            excludes: workspace.exclude.into_iter().map(Pattern::from).collect(),
            requirements: Vec::new(),
            sources,
            overrides: uv
                .override_dependencies
                .into_iter()
                .map(|each| Written(each.0.into()))
                .collect(),
        }
    }

    /// What the `uv` tables of the text of the `pyproject.toml` at `manifest` declare.
    ///
    /// # Errors
    ///
    /// `Unreadable` when the text is not TOML.
    pub(super) fn declared(
        &self,
        manifest: &ManifestPath,
        text: NameText<'_>,
    ) -> Result<Declared, ManifestReadingError> {
        let unreadable = |error: DeError| ManifestReadingError::Unreadable {
            reason: ToolMessage::from(error.message().to_owned()),
        };
        let pyproject: Table = toml::from_str(<&str>::from(text)).map_err(unreadable)?;
        let tool = match pyproject.get(TOOL_TABLE) {
            Some(table) => table.clone().try_into::<ToolSchema>().map_err(unreadable)?,
            None => ToolSchema::default(),
        };
        let uv = match tool.uv {
            Some(table) => table.try_into::<UvSchema>().map_err(unreadable)?,
            None => UvSchema::default(),
        };
        Ok(self.project(ManifestSchema {
            directory: UvDirectorySchema(Directory::from(manifest).0.into()),
            uv,
        }))
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
