//! The shape of the tables of a `pyproject.toml` that the standards define, which the language does not control, and their conversion
//! into the port's own types: PEP 621 for the package and its requirements, PEP 735 for the groups of requirements, PEP 518 for what
//! building needs.
use super::adapter::ManifestReadingPep621Adapter;
use super::constants::NO_VALID_SOURCE_MAPPING;
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::{
    Declared, Interpreter, Location, ManifestDiagnostic, MetadataDemand, Naming, PackageName,
    Phase, Reason, Reference, Requirement, Validation, Written,
};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::types::ManifestRead;
use pep508_rs::{Requirement as Pep508RsRequirement, VerbatimUrl};
use pyproject_toml::PyProjectToml;
use ryo_language::ByteSpan;
use ryo_language::DependencyKind;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Optionality;
use ryo_language::author::types::ToolMessage;
use serde::Deserialize;
use std::collections::BTreeMap;
use toml::Table;
use toml::de::{DeTable, Deserializer, Error as DeError};

/// A string value read from a PEP 621 / PEP 735 / PEP 518 table.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct TextSchema(String);

/// A dependency-group or optional-dependency table key.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct KeySchema(String);

/// A `pyproject.toml`.
#[derive(Debug, Default, Deserialize)]
struct PyprojectSchema {
    /// The `[project]` table: the package and its requirements.
    project: Option<ProjectSchema>,
    /// The `[dependency-groups]` table: named groups of requirements.
    #[serde(default, rename = "dependency-groups")]
    dependency_groups: BTreeMap<KeySchema, Vec<GroupEntrySchema>>,
    /// The `[build-system]` table: what building the package needs.
    #[serde(rename = "build-system")]
    build_system: Option<BuildSystemSchema>,
}

/// A `[project]`.
#[derive(Debug, Default, Deserialize)]
struct ProjectSchema {
    /// The package's name.
    name: Option<TextSchema>,
    /// The requirements the package runs with.
    #[serde(default)]
    dependencies: Vec<TextSchema>,
    /// The extras, each with the requirements it adds.
    #[serde(default, rename = "optional-dependencies")]
    optional_dependencies: BTreeMap<KeySchema, Vec<TextSchema>>,
}

/// An entry of a group of requirements: a requirement, or the inclusion of another group, which names no requirement of its own: the
/// included group's are counted once, as that group's.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum GroupEntrySchema {
    /// A requirement, as PEP 508 writes it.
    Requirement(TextSchema),
    /// An `{include-group = "..."}` table, which brings in another group's requirements.
    Inclusion(Table),
}

/// A `[build-system]`.
#[derive(Debug, Default, Deserialize)]
struct BuildSystemSchema {
    /// The requirements building the package needs.
    #[serde(default)]
    requires: Vec<TextSchema>,
}

impl From<TextSchema> for Written {
    fn from(text: TextSchema) -> Self {
        Self(text.0.into())
    }
}

impl<I, P: PackagesServicePort, D: DependenciesServicePort> ManifestReadingPep621Adapter<I, P, D> {
    /// The requirements `texts` are, all of one kind.
    fn requirements(
        &self,
        texts: Vec<TextSchema>,
        kind: DependencyKind,
        optional: Optionality,
    ) -> impl Iterator<Item = Requirement> {
        texts.into_iter().map(move |text| {
            let written = Written::from(text);
            let specifier = self.requirements.packages.specifier_of(&written);
            Requirement {
                exact: self.requirements.dependencies.pep440_exactness(&specifier),
                specifier,
                origin: self.requirements.packages.origin_of(&written),
                checkout: self.requirements.dependencies.checkout_of(&written),
                interpreter: Interpreter::default(),
                written,
                kind,
                optional,
                reference: Reference::Named,
            }
        })
    }

    /// Translate PEP 621 metadata and dependency groups into a package declaration.
    fn project(&self, schema: PyprojectSchema) -> Declared {
        let project = schema.project.unwrap_or_default();
        let name = project.name.map_or(Naming::Unnamed, |name| {
            Naming::Named(PackageName(name.0.into()))
        });
        let mut all: Vec<Requirement> = self
            .requirements(
                project.dependencies,
                DependencyKind::Normal,
                Optionality::Required,
            )
            .collect();
        for texts in project.optional_dependencies.into_values() {
            all.extend(self.requirements(texts, DependencyKind::Normal, Optionality::Optional));
        }
        for entries in schema.dependency_groups.into_values() {
            let texts = entries
                .into_iter()
                .filter_map(|entry| match entry {
                    GroupEntrySchema::Requirement(text) => Some(text),
                    GroupEntrySchema::Inclusion(table) => {
                        drop(table);
                        None
                    }
                })
                .collect();
            all.extend(self.requirements(texts, DependencyKind::Dev, Optionality::Required));
        }
        all.extend(self.requirements(
            schema.build_system.unwrap_or_default().requires,
            DependencyKind::Build,
            Optionality::Required,
        ));
        Declared {
            name,
            members: Vec::new(),
            excludes: Vec::new(),
            requirements: all,
            sources: Vec::new(),
            overrides: Vec::new(),
        }
    }

    /// Parse once, retaining borrowed spelling and source ranges across the two deserializer views.
    pub(super) fn decode(&self, text: NameText<'_>, demand: MetadataDemand) -> ManifestRead {
        let raw = <&str>::from(text);
        let document = match DeTable::parse(raw) {
            Ok(document) => document,
            Err(error) => {
                let validation = (demand != MetadataDemand::Projection)
                    .then(|| validation_error(text, Phase::Parse, &error));
                return ManifestRead {
                    declaration: (demand != MetadataDemand::Diagnostics).then(|| {
                        Err(ManifestReadingError::Unreadable {
                            reason: ToolMessage::from(error.message().to_owned()),
                        })
                    }),
                    validation,
                    consulted: Vec::new(),
                };
            }
        };
        let validation = if demand == MetadataDemand::Projection {
            None
        } else {
            Some(
                match PyProjectToml::deserialize(Deserializer::from(document.clone())) {
                    Ok(_) => Validation::default(),
                    Err(error) => validation_error(text, Phase::Validation, &error),
                },
            )
        };
        let declaration = if demand == MetadataDemand::Diagnostics {
            None
        } else {
            Some(
                PyprojectSchema::deserialize(Deserializer::from(document))
                    .map_err(|error| ManifestReadingError::Unreadable {
                        reason: ToolMessage::from(error.message().to_owned()),
                    })
                    .and_then(|schema| self.projected(schema)),
            )
        };
        ManifestRead {
            declaration,
            validation,
            consulted: Vec::new(),
        }
    }

    /// PEP dependency fields must contain real requirements; retain their original spelling after validation.
    fn projected(&self, schema: PyprojectSchema) -> Result<Declared, ManifestReadingError> {
        let project = schema.project.as_ref();
        let normal = project
            .into_iter()
            .flat_map(|project| project.dependencies.iter());
        let optional = project
            .into_iter()
            .flat_map(|project| project.optional_dependencies.values().flatten());
        let build = schema
            .build_system
            .iter()
            .flat_map(|build| build.requires.iter());
        let groups = schema
            .dependency_groups
            .values()
            .flatten()
            .filter_map(|entry| match entry {
                GroupEntrySchema::Requirement(text) => Some(text),
                GroupEntrySchema::Inclusion(_) => None,
            });
        for text in normal.chain(optional).chain(build).chain(groups) {
            drop(
                text.0
                    .parse::<Pep508RsRequirement<VerbatimUrl>>()
                    .map_err(|error| ManifestReadingError::Unreadable {
                        reason: ToolMessage::from(error.to_string()),
                    })?,
            );
        }
        Ok(self.project(schema))
    }
}

/// Builds a `Validation` record from a TOML parse or schema error.
fn validation_error(text: NameText<'_>, phase: Phase, error: &DeError) -> Validation {
    let raw = <&str>::from(text);
    let location = match error.span() {
        None => Location::FileOrigin,
        Some(range) => {
            let offsets = if let (Ok(start), Ok(end)) =
                (u32::try_from(range.start), u32::try_from(range.end))
            {
                Some((start, end))
            } else {
                None
            };
            let Some((start, end)) =
                offsets.filter(|_| range.start <= range.end && raw.get(range.clone()).is_some())
            else {
                return Validation {
                    diagnostics: Vec::new(),
                    incomplete: Some(Reason(NO_VALID_SOURCE_MAPPING.into())),
                };
            };
            Location::Span(ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
            })
        }
    };
    Validation {
        diagnostics: vec![ManifestDiagnostic {
            phase,
            location,
            message: Reason(error.message().into()),
        }],
        incomplete: None,
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
