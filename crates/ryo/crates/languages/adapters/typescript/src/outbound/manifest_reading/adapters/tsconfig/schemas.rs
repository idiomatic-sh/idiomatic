//! The project configuration's shape (JSONC) and its conversion to references between packages, the configurations it extends, and
//! the paths its imports are found under.

use std::collections::BTreeMap;

use super::constants::{CONFIGURATION_EXTENSION, CURRENT, JSON_SUFFIX};
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{
    AliasPattern, Declared, Directory, PathAlias, RepositoryPath,
};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use ryo_language::ManifestFile;
use serde::Deserialize;

/// A string value read from `tsconfig.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct TsconfigTextSchema(String);

/// A path alias pattern key read from `tsconfig.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct TsconfigKeySchema(String);

/// Whether a configuration path already carries the `.json` suffix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JsonSuffixSchema {
    /// Path ends with lowercase `.json`.
    Present,
    /// Path omits the `.json` suffix.
    Absent,
}

/// One entry of `references`: a project the configuration builds on.
#[derive(Deserialize)]
struct ReferenceSchema {
    /// The referenced project's directory or configuration file.
    path: TsconfigTextSchema,
}

/// `extends`: one configuration, or several, applied in order.
#[derive(Deserialize)]
#[serde(untagged)]
enum ExtendsSchema {
    /// One configuration.
    One(TsconfigTextSchema),
    /// Several configurations, applied in order.
    Many(Vec<TsconfigTextSchema>),
}

/// The parts of `compilerOptions` that say where imports are found.
#[derive(Default, Deserialize)]
struct CompilerOptionsSchema {
    /// The directory non-relative imports are resolved from.
    #[serde(default, rename = "baseUrl")]
    base_url: Option<TsconfigTextSchema>,
    /// The patterns imports are mapped through, each to the paths it may resolve to.
    #[serde(default)]
    paths: BTreeMap<TsconfigKeySchema, Vec<TsconfigTextSchema>>,
}

/// The parts of a project configuration the adapter reads.
#[derive(Default, Deserialize)]
struct ConfigSchema {
    /// The projects it references.
    #[serde(default)]
    references: Vec<ReferenceSchema>,
    /// The configurations it extends.
    #[serde(default)]
    extends: Option<ExtendsSchema>,
    /// Its compiler options.
    #[serde(default, rename = "compilerOptions")]
    compiler_options: CompilerOptionsSchema,
}

/// The configuration to read, as the adapter hands it over.
pub(super) struct TsconfigManifestSchema<'a> {
    /// The configuration's path and text.
    pub manifest: &'a ManifestFile,
}

/// Whether `path` ends with the exact lowercase `.json` suffix, as TypeScript matches configuration filenames.
fn json_suffix(path: RepositoryPath<'_>) -> JsonSuffixSchema {
    if matches!(path.0.rsplit_once('.'), Some((_, JSON_SUFFIX))) {
        JsonSuffixSchema::Present
    } else {
        JsonSuffixSchema::Absent
    }
}

impl TryFrom<TsconfigManifestSchema<'_>> for Declared {
    type Error = ManifestReadingError;

    fn try_from(input: TsconfigManifestSchema<'_>) -> Result<Self, Self::Error> {
        let manifest = input.manifest;
        let base = PackagesService.directory(RepositoryPath(manifest.path.as_ref()));
        let options = jsonc_parser::ParseOptions {
            allow_comments: true,
            allow_trailing_commas: true,
            allow_loose_object_property_names: false,
            allow_missing_commas: false,
            allow_single_quoted_strings: false,
            allow_hexadecimal_numbers: false,
            allow_unary_plus_numbers: false,
            allow_bare_decimal_point_numbers: false,
            allow_extended_string_escapes: false,
            allow_non_finite_numbers: false,
        };
        let config: ConfigSchema =
            jsonc_parser::parse_to_serde_value(manifest.text.as_ref(), &options)
                .map_err(|error| ManifestReadingError::Unreadable(error.to_string().into()))?;
        let base_url = config
            .compiler_options
            .base_url
            .map(|url| PackagesService.relative(base, RepositoryPath(&url.0)));
        let from = base_url.as_ref().map_or(base, |url| Directory(&url.0));
        let extended = match config.extends {
            Some(ExtendsSchema::One(one)) => vec![one],
            Some(ExtendsSchema::Many(many)) => many,
            None => Vec::new(),
        };
        Ok(Declared {
            references: config
                .references
                .into_iter()
                .map(|reference| {
                    let path = match json_suffix(RepositoryPath(&reference.path.0)) {
                        JsonSuffixSchema::Present => reference.path.0,
                        JsonSuffixSchema::Absent => format!("{}/tsconfig.json", reference.path.0),
                    };
                    PackagesService.relative(base, RepositoryPath(&path))
                })
                .collect(),
            aliases: config
                .compiler_options
                .paths
                .into_iter()
                .map(|(pattern, targets)| PathAlias {
                    pattern: AliasPattern(pattern.0.into()),
                    targets: targets
                        .iter()
                        .map(|target| PackagesService.relative(from, RepositoryPath(&target.0)))
                        .collect(),
                })
                .collect(),
            // A configuration a package publishes (`@tsconfig/node20/tsconfig.json`) is not the repository's: only a path is followed.
            extends: extended
                .into_iter()
                .filter(|path| path.0.starts_with(CURRENT))
                .map(|path| {
                    let path = match json_suffix(RepositoryPath(&path.0)) {
                        JsonSuffixSchema::Present => path.0,
                        JsonSuffixSchema::Absent => format!("{}{CONFIGURATION_EXTENSION}", path.0),
                    };
                    PackagesService.relative(base, RepositoryPath(&path))
                })
                .collect(),
            base_url,
            ..Declared::default()
        })
    }
}

/// Read the project configuration into the domain's declaration: its references, as the configuration files they point at.
pub(super) fn read(manifest: &ManifestFile) -> Result<Declared, ManifestReadingError> {
    Declared::try_from(TsconfigManifestSchema { manifest })
}
