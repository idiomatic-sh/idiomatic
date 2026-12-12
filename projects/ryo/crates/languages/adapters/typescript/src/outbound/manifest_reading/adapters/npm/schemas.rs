//! The package manifest's shape as npm and Yarn write it, with the overrides pnpm writes in it, and its conversion to a package
//! declaration.

use crate::domain::catalogs::interface::Catalogs as _;
use crate::domain::catalogs::service::CatalogsService;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{
    Binding, Declared, ManifestKind, ManifestPath, PackageName, RepositoryPath, Spec, Version,
};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use ryo_language::{DependencyKind, FilePath, ManifestFile, Optionality};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// A string value read from a `package.json` manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct NpmTextSchema(String);

/// A dependency, override, or peer-meta key read from a `package.json` manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(transparent)]
struct NpmKeySchema(String);

/// A boolean flag read from a `package.json` manifest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
struct NpmFlagSchema(bool);

/// The manifest to read and the files its workspace globs may match.
pub(super) struct NpmManifestSchema<'a> {
    /// The manifest's path and text.
    pub manifest: &'a ManifestFile,
    /// The repository's files, which the workspace globs select members from.
    pub candidates: &'a [FilePath],
}

/// `workspaces`: the member globs, as a list or under `packages`.
#[derive(Deserialize)]
#[serde(untagged)]
enum NpmWorkspacesSchema {
    /// The member globs, written as a list.
    List(Vec<NpmTextSchema>),
    /// The object form Yarn also accepts.
    Object {
        /// The member globs.
        #[serde(default)]
        packages: Vec<NpmTextSchema>,
    },
}

/// The parts of a package manifest a declaration is read from.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NpmPackageSchema {
    /// The package's name.
    name: Option<NpmTextSchema>,
    /// The workspace's members.
    workspaces: Option<NpmWorkspacesSchema>,
    /// The packages it needs to run, by name and spec.
    #[serde(default)]
    dependencies: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// The packages it needs to be developed.
    #[serde(default)]
    dev_dependencies: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// The packages it expects the dependent to provide.
    #[serde(default)]
    peer_dependencies: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// The packages it runs without when they fail to install.
    #[serde(default)]
    optional_dependencies: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// What it says of each peer dependency: whether it is optional.
    #[serde(default)]
    peer_dependencies_meta: BTreeMap<NpmKeySchema, PeerMetaSchema>,
    /// npm's overrides: a spec for a package, or an object whose `.` is the spec for the package and whose other keys are for what
    /// it depends on.
    #[serde(default)]
    overrides: BTreeMap<NpmKeySchema, OverrideSchema>,
    /// Yarn's resolutions, which Bun reads too: a spec for each package.
    #[serde(default)]
    resolutions: BTreeMap<NpmKeySchema, NpmTextSchema>,
    /// pnpm's settings in the manifest, read for its overrides.
    pnpm: Option<PnpmSchema>,
}

/// One of npm's overrides.
#[derive(Deserialize)]
#[serde(untagged)]
enum OverrideSchema {
    /// The spec that replaces the package.
    Spec(NpmTextSchema),
    /// The spec for the package under `.`, and the overrides of what it depends on, which are not about the package.
    Nested {
        /// The spec for the package, when there is one.
        #[serde(rename = ".")]
        own: Option<NpmTextSchema>,
    },
}

/// The `pnpm` settings of a manifest.
#[derive(Default, Deserialize)]
struct PnpmSchema {
    /// A spec for each package.
    #[serde(default)]
    overrides: BTreeMap<NpmKeySchema, NpmTextSchema>,
}

/// What `peerDependenciesMeta` says of one peer dependency.
#[derive(Default, Deserialize)]
struct PeerMetaSchema {
    /// Whether the dependent works without the peer.
    #[serde(default)]
    optional: NpmFlagSchema,
}

/// The specs the manifest puts in the place of every dependency on a package, by its name: npm's `overrides`, then Yarn's
/// `resolutions`, then pnpm's `overrides`, the first that names a package kept. A key that selects only some of a package's
/// dependents is no override of a dependency's own.
fn overrides_of(
    overrides: BTreeMap<NpmKeySchema, OverrideSchema>,
    resolutions: BTreeMap<NpmKeySchema, NpmTextSchema>,
    pnpm: Option<PnpmSchema>,
) -> BTreeMap<PackageName, Version> {
    let mut found = BTreeMap::new();
    let written = overrides
        .into_iter()
        .filter_map(|(key, each)| match each {
            OverrideSchema::Spec(spec) => Some((key, spec)),
            OverrideSchema::Nested { own } => own.map(|spec| (key, spec)),
        })
        .chain(resolutions)
        .chain(pnpm.into_iter().flat_map(|settings| settings.overrides));
    for (key, spec) in written {
        if let Some(name) = CatalogsService.overridden(Binding(&key.0)) {
            let _: &mut Version = found.entry(name).or_insert(Version(spec.0.into()));
        }
    }
    found
}

/// Selects workspace member manifests matching `workspaces` globs from `candidates`.
fn workspace_members(
    base: crate::domain::packages::types::Directory<'_>,
    manifest_path: &FilePath,
    candidates: &[FilePath],
    workspaces: Option<NpmWorkspacesSchema>,
) -> Result<Vec<ManifestPath>, ManifestReadingError> {
    let mut members = BTreeSet::new();
    let patterns = match workspaces {
        Some(
            NpmWorkspacesSchema::List(patterns)
            | NpmWorkspacesSchema::Object { packages: patterns },
        ) => patterns,
        None => Vec::new(),
    };
    let mut includes = Vec::new();
    let mut excludes = Vec::new();
    for pattern in patterns {
        let (negated, pattern) = pattern
            .0
            .strip_prefix('!')
            .map_or((false, pattern.0.as_str()), |pattern| (true, pattern));
        let pattern = PackagesService.relative(base, RepositoryPath(pattern));
        let matcher = globset::GlobBuilder::new(&pattern.0)
            .literal_separator(true)
            .build()
            .map_err(|error| ManifestReadingError::Unreadable(error.to_string().into()))?
            .compile_matcher();
        if negated {
            excludes.push(matcher);
        } else {
            includes.push(matcher);
        }
    }
    for candidate in candidates {
        let candidate_path = candidate.as_ref();
        if candidate != manifest_path
            && PackagesService.is_package(RepositoryPath(candidate_path)) == ManifestKind::Package
            && includes.iter().any(|pattern| {
                pattern.is_match(PackagesService.directory(RepositoryPath(candidate_path)).0)
            })
            && !excludes.iter().any(|pattern| {
                pattern.is_match(PackagesService.directory(RepositoryPath(candidate_path)).0)
            })
        {
            let _: bool = members.insert(ManifestPath(candidate_path.into()));
        }
    }
    Ok(members.into_iter().collect())
}

impl TryFrom<NpmManifestSchema<'_>> for Declared {
    type Error = ManifestReadingError;

    fn try_from(input: NpmManifestSchema<'_>) -> Result<Self, Self::Error> {
        let base = PackagesService.directory(RepositoryPath(input.manifest.path.as_ref()));
        let text = input.manifest.text.as_ref();
        let package: NpmPackageSchema = serde_json::from_str(text)
            .map_err(|error| ManifestReadingError::Unreadable(error.to_string().into()))?;
        let members = workspace_members(
            base,
            &input.manifest.path,
            input.candidates,
            package.workspaces,
        )?;
        let mut requirements = Vec::new();
        for (table, kind, optional) in [
            (
                &package.dependencies,
                DependencyKind::Normal,
                Optionality::Required,
            ),
            (
                &package.dev_dependencies,
                DependencyKind::Dev,
                Optionality::Required,
            ),
            (
                &package.peer_dependencies,
                DependencyKind::Peer,
                Optionality::Required,
            ),
            (
                &package.optional_dependencies,
                DependencyKind::Normal,
                Optionality::Optional,
            ),
        ] {
            for (binding, version) in table {
                if kind == DependencyKind::Normal
                    && optional == Optionality::Required
                    && package.optional_dependencies.contains_key(binding)
                {
                    continue;
                }
                let optional = if kind == DependencyKind::Peer
                    && package
                        .peer_dependencies_meta
                        .get(binding)
                        .is_some_and(|meta| meta.optional.0)
                {
                    Optionality::Optional
                } else {
                    optional
                };
                requirements.push(CatalogsService.requirement(
                    base,
                    Binding(&binding.0),
                    Spec(&version.0),
                    kind,
                    optional,
                ));
            }
        }
        let overrides = overrides_of(package.overrides, package.resolutions, package.pnpm);
        Ok(Declared {
            name: package.name.map(|name| PackageName(name.0.into())),
            members,
            requirements,
            overrides,
            ..Declared::default()
        })
    }
}

/// Read the external manifest into the domain's declaration.
pub(super) fn read(
    manifest: &ManifestFile,
    candidates: &[FilePath],
) -> Result<Declared, ManifestReadingError> {
    Declared::try_from(NpmManifestSchema {
        manifest,
        candidates,
    })
}
