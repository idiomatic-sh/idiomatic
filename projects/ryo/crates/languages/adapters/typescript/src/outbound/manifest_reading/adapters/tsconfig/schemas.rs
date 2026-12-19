//! The project configuration's shape (JSONC) and its conversion to references between packages, the configurations it extends, and
//! the paths its imports are found under.
use super::adapter::ManifestReadingTsconfigAdapter;
use super::constants::{CONFIGURATION_EXTENSION, CURRENT, JSON_SUFFIX};
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::domain::packages::types::{
    AliasPattern, Declared, Directory, PathAlias, RepositoryPath,
};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use jsonc_parser::ParseOptions;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use serde::Deserialize;
use std::collections::BTreeMap;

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

/// Whether `path` ends with the exact lowercase `.json` suffix, as TypeScript matches configuration filenames.
fn json_suffix(path: RepositoryPath<'_>) -> JsonSuffixSchema {
    if matches!(path.0.rsplit_once('.'), Some((_, JSON_SUFFIX))) {
        JsonSuffixSchema::Present
    } else {
        JsonSuffixSchema::Absent
    }
}

impl From<TsconfigKeySchema> for AliasPattern {
    fn from(pattern: TsconfigKeySchema) -> Self {
        Self(pattern.0.into())
    }
}

impl<I, P: ManifestPathsServicePort> ManifestReadingTsconfigAdapter<I, P> {
    /// Decode a manifest and apply the provider's package rules.
    pub(super) fn read(&self, manifest: &ManifestFile) -> Result<Declared, ManifestReadingError> {
        let options = ParseOptions {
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
        let base = self
            .packages
            .directory(RepositoryPath(manifest.path.as_ref()));
        let base_url = config
            .compiler_options
            .base_url
            .map(|url| self.packages.relative(base, RepositoryPath(&url.0)));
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
                    self.packages.relative(base, RepositoryPath(&path))
                })
                .collect(),
            aliases: config
                .compiler_options
                .paths
                .into_iter()
                .map(|(pattern, targets)| PathAlias {
                    pattern: AliasPattern::from(pattern),
                    targets: targets
                        .iter()
                        .map(|target| self.packages.relative(from, RepositoryPath(&target.0)))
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
                    self.packages.relative(base, RepositoryPath(&path))
                })
                .collect(),
            base_url,
            ..Declared::default()
        })
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
